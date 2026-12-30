use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use jabaz_models::{
    redact_secrets, validate_redirect_uri, validate_snowflake, AuthConnectionState,
    AuthSessionSummary, DiscordUserProfile, ValidationError,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::SocketAddr;
use subtle::ConstantTimeEq;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

pub const DISCORD_AUTHORIZE_ENDPOINT: &str = "https://discord.com/oauth2/authorize";
pub const DISCORD_TOKEN_ENDPOINT: &str = "https://discord.com/api/v10/oauth2/token";
pub const DISCORD_REVOKE_ENDPOINT: &str = "https://discord.com/api/v10/oauth2/token/revoke";
pub const DISCORD_USER_ME_ENDPOINT: &str = "https://discord.com/api/v10/users/@me";
pub const DEFAULT_STATE_TTL_SECS: i64 = 300;

#[derive(Debug, Error)]
pub enum OAuthError {
    #[error("Validation error: {0}")]
    Validation(#[from] ValidationError),
    #[error("Discord Client ID is required before starting OAuth2 login")]
    MissingClientId,
    #[error("OAuth2 state parameter is missing or malformed")]
    InvalidState,
    #[error("OAuth2 state verification failed (CSRF protection)")]
    StateMismatch,
    #[error("OAuth2 state has expired; please restart login")]
    StateExpired,
    #[error("OAuth2 state was already consumed (replay blocked)")]
    StateAlreadyUsed,
    #[error("OAuth2 redirect URI mismatch")]
    RedirectUriMismatch,
    #[error("Discord authorization returned an error: {0}")]
    RemoteDenied(String),
    #[error("HTTP communication error: {0}")]
    Http(String),
    #[error("Loopback callback listener error: {0}")]
    Loopback(String),
}

#[derive(Debug, Clone)]
pub struct PendingOAuthChallenge {
    pub state: String,
    pub code_verifier: String,
    pub code_challenge: String,
    pub client_id: String,
    pub redirect_uri: String,
    pub scopes: Vec<String>,
    pub created_at_epoch_ms: i64,
    pub expires_at_epoch_ms: i64,
    pub consumed: bool,
}

#[derive(Debug, Default)]
pub struct OAuthStateStore {
    pending: HashMap<String, PendingOAuthChallenge>,
}

impl OAuthStateStore {
    pub fn new() -> Self {
        Self {
            pending: HashMap::new(),
        }
    }

    pub fn create_challenge(
        &mut self,
        client_id: &str,
        redirect_uri: &str,
        scopes: Vec<String>,
        now_epoch_ms: i64,
    ) -> Result<(PendingOAuthChallenge, String), OAuthError> {
        let trimmed_id = client_id.trim();
        if trimmed_id.is_empty() {
            return Err(OAuthError::MissingClientId);
        }
        validate_snowflake(trimmed_id)?;
        let validated_redirect = validate_redirect_uri(redirect_uri)?;

        // Enforce minimal scopes — never request arbitrary message-read or self-bot privileges.
        let safe_scopes: Vec<String> = if scopes.is_empty() {
            vec!["identify".to_string()]
        } else {
            scopes
                .into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| matches!(s.as_str(), "identify" | "guilds"))
                .collect()
        };
        let final_scopes = if safe_scopes.is_empty() {
            vec!["identify".to_string()]
        } else {
            safe_scopes
        };

        let mut state_bytes = [0u8; 32];
        let mut verifier_bytes = [0u8; 48];
        rand::thread_rng().fill_bytes(&mut state_bytes);
        rand::thread_rng().fill_bytes(&mut verifier_bytes);

        let state = URL_SAFE_NO_PAD.encode(state_bytes);
        let code_verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);
        let code_challenge = compute_pkce_s256(&code_verifier);

        // Evict expired unconsumed states
        self.pending
            .retain(|_, v| !v.consumed && now_epoch_ms <= v.expires_at_epoch_ms);

        let challenge = PendingOAuthChallenge {
            state: state.clone(),
            code_verifier,
            code_challenge: code_challenge.clone(),
            client_id: trimmed_id.to_string(),
            redirect_uri: validated_redirect.to_string(),
            scopes: final_scopes.clone(),
            created_at_epoch_ms: now_epoch_ms,
            expires_at_epoch_ms: now_epoch_ms + DEFAULT_STATE_TTL_SECS * 1000,
            consumed: false,
        };

        let mut auth_url = Url::parse(DISCORD_AUTHORIZE_ENDPOINT)
            .map_err(|e| OAuthError::Http(e.to_string()))?;
        auth_url
            .query_pairs_mut()
            .append_pair("client_id", &challenge.client_id)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", &challenge.redirect_uri)
            .append_pair("scope", &final_scopes.join(" "))
            .append_pair("state", &challenge.state)
            .append_pair("code_challenge", &challenge.code_challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("prompt", "consent");

        self.pending.insert(state, challenge.clone());
        Ok((challenge, auth_url.to_string()))
    }

    pub fn validate_and_consume(
        &mut self,
        returned_state: &str,
        expected_redirect_uri: &str,
        now_epoch_ms: i64,
    ) -> Result<PendingOAuthChallenge, OAuthError> {
        let candidate = returned_state.trim();
        if candidate.is_empty() {
            return Err(OAuthError::InvalidState);
        }

        // Constant-time search across stored challenge keys
        let matched_key = self
            .pending
            .keys()
            .find(|k| {
                let kb = k.as_bytes();
                let cb = candidate.as_bytes();
                kb.len() == cb.len() && bool::from(kb.ct_eq(cb))
            })
            .cloned();

        let Some(key) = matched_key else {
            return Err(OAuthError::StateMismatch);
        };

        let entry = self
            .pending
            .get_mut(&key)
            .ok_or(OAuthError::StateMismatch)?;

        if entry.consumed {
            return Err(OAuthError::StateAlreadyUsed);
        }
        if now_epoch_ms > entry.expires_at_epoch_ms {
            entry.consumed = true;
            return Err(OAuthError::StateExpired);
        }
        if entry.redirect_uri != expected_redirect_uri.trim() {
            return Err(OAuthError::RedirectUriMismatch);
        }

        entry.consumed = true;
        Ok(entry.clone())
    }
}

pub fn compute_pkce_s256(code_verifier: &str) -> String {
    let digest = Sha256::digest(code_verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscordTokenResponse {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub refresh_token: Option<String>,
    pub scope: String,
}

#[derive(Debug, Deserialize)]
struct DiscordApiUser {
    id: String,
    username: String,
    global_name: Option<String>,
    avatar: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AuthenticatedDiscordSession {
    pub summary: AuthSessionSummary,
    pub access_token: String,
    pub refresh_token: Option<String>,
}

pub async fn exchange_authorization_code(
    http: &reqwest::Client,
    challenge: &PendingOAuthChallenge,
    code: &str,
    now_epoch_ms: i64,
) -> Result<AuthenticatedDiscordSession, OAuthError> {
    let trimmed_code = code.trim();
    if trimmed_code.is_empty() || trimmed_code.len() > 256 {
        return Err(OAuthError::RemoteDenied("Invalid authorization code".into()));
    }

    let params = [
        ("client_id", challenge.client_id.as_str()),
        ("grant_type", "authorization_code"),
        ("code", trimmed_code),
        ("redirect_uri", challenge.redirect_uri.as_str()),
        ("code_verifier", challenge.code_verifier.as_str()),
    ];

    let resp = http
        .post(DISCORD_TOKEN_ENDPOINT)
        .form(&params)
        .send()
        .await
        .map_err(|e| OAuthError::Http(redact_secrets(&e.to_string())))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(OAuthError::Http(format!(
            "Discord token exchange failed ({status}): {}",
            redact_secrets(&body)
        )));
    }

    let token_data: DiscordTokenResponse = resp
        .json()
        .await
        .map_err(|e| OAuthError::Http(redact_secrets(&e.to_string())))?;

    let profile = fetch_user_profile(http, &token_data.access_token).await?;
    let expires_at = now_epoch_ms + token_data.expires_in.max(60) * 1000;
    let scopes = token_data
        .scope
        .split_whitespace()
        .map(ToString::to_string)
        .collect();

    let summary = AuthSessionSummary {
        state: AuthConnectionState::Connected,
        user: Some(profile),
        scopes,
        expires_at_epoch_ms: Some(expires_at),
        connected_at_epoch_ms: Some(now_epoch_ms),
        has_refresh_token: token_data.refresh_token.is_some(),
        client_id: challenge.client_id.clone(),
        redirect_uri: challenge.redirect_uri.clone(),
        last_error: None,
    };

    Ok(AuthenticatedDiscordSession {
        summary,
        access_token: token_data.access_token,
        refresh_token: token_data.refresh_token,
    })
}

pub async fn refresh_oauth_session(
    http: &reqwest::Client,
    client_id: &str,
    redirect_uri: &str,
    refresh_token: &str,
    now_epoch_ms: i64,
) -> Result<AuthenticatedDiscordSession, OAuthError> {
    validate_snowflake(client_id)?;
    let params = [
        ("client_id", client_id.trim()),
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token.trim()),
    ];

    let resp = http
        .post(DISCORD_TOKEN_ENDPOINT)
        .form(&params)
        .send()
        .await
        .map_err(|e| OAuthError::Http(redact_secrets(&e.to_string())))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(OAuthError::Http(format!(
            "Session refresh failed ({status}): {}",
            redact_secrets(&body)
        )));
    }

    let token_data: DiscordTokenResponse = resp
        .json()
        .await
        .map_err(|e| OAuthError::Http(redact_secrets(&e.to_string())))?;
    let profile = fetch_user_profile(http, &token_data.access_token).await?;
    let expires_at = now_epoch_ms + token_data.expires_in.max(60) * 1000;
    let scopes = token_data
        .scope
        .split_whitespace()
        .map(ToString::to_string)
        .collect();

    Ok(AuthenticatedDiscordSession {
        summary: AuthSessionSummary {
            state: AuthConnectionState::Connected,
            user: Some(profile),
            scopes,
            expires_at_epoch_ms: Some(expires_at),
            connected_at_epoch_ms: Some(now_epoch_ms),
            has_refresh_token: token_data.refresh_token.is_some(),
            client_id: client_id.trim().to_string(),
            redirect_uri: redirect_uri.trim().to_string(),
            last_error: None,
        },
        access_token: token_data.access_token,
        refresh_token: token_data.refresh_token,
    })
}

pub async fn revoke_oauth_token(
    http: &reqwest::Client,
    client_id: &str,
    token: &str,
) -> Result<(), OAuthError> {
    if client_id.trim().is_empty() || token.trim().is_empty() {
        return Ok(());
    }
    let params = [("client_id", client_id.trim()), ("token", token.trim())];
    let _ = http.post(DISCORD_REVOKE_ENDPOINT).form(&params).send().await;
    Ok(())
}

pub async fn fetch_user_profile(
    http: &reqwest::Client,
    access_token: &str,
) -> Result<DiscordUserProfile, OAuthError> {
    let resp = http
        .get(DISCORD_USER_ME_ENDPOINT)
        .bearer_auth(access_token.trim())
        .send()
        .await
        .map_err(|e| OAuthError::Http(redact_secrets(&e.to_string())))?;

    if !resp.status().is_success() {
        let status = resp.status();
        return Err(OAuthError::Http(format!(
            "Failed to fetch Discord profile ({status})"
        )));
    }

    let api_user: DiscordApiUser = resp
        .json()
        .await
        .map_err(|e| OAuthError::Http(redact_secrets(&e.to_string())))?;

    let avatar_url =
        DiscordUserProfile::compute_avatar_url(&api_user.id, api_user.avatar.as_deref());

    Ok(DiscordUserProfile {
        id: api_user.id,
        username: api_user.username,
        global_name: api_user.global_name,
        avatar: api_user.avatar,
        avatar_url,
    })
}

pub fn evaluate_session_lifecycle(
    summary: &AuthSessionSummary,
    now_epoch_ms: i64,
) -> AuthConnectionState {
    if summary.user.is_none() {
        return match summary.state {
            AuthConnectionState::Authenticating | AuthConnectionState::Error => summary.state,
            _ => AuthConnectionState::Disconnected,
        };
    }
    let Some(exp) = summary.expires_at_epoch_ms else {
        return summary.state;
    };
    let remaining_ms = exp.saturating_sub(now_epoch_ms);
    if remaining_ms <= 0 {
        AuthConnectionState::Expired
    } else if remaining_ms <= 10 * 60 * 1000 {
        AuthConnectionState::ExpiringSoon
    } else {
        AuthConnectionState::Connected
    }
}

#[derive(Debug, Clone)]
pub struct OAuthCallbackPayload {
    pub code: String,
    pub state: String,
}

/// Binds strictly to 127.0.0.1:<port> matching redirect_uri and awaits a single OAuth2 callback request.
pub async fn await_loopback_callback(
    redirect_uri: &str,
    timeout_secs: u64,
) -> Result<OAuthCallbackPayload, OAuthError> {
    let parsed = validate_redirect_uri(redirect_uri)?;
    let port = parsed
        .port()
        .ok_or_else(|| OAuthError::Loopback("Loopback redirect URI requires explicit port".into()))?;
    let addr: SocketAddr = format!("127.0.0.1:{port}")
        .parse()
        .map_err(|e| OAuthError::Loopback(format!("Invalid loopback bind addr: {e}")))?;

    let listener = TcpListener::bind(addr)
        .await
        .map_err(|e| OAuthError::Loopback(format!("Failed to bind {addr}: {e}")))?;

    let accept_res = tokio::time::timeout(
        std::time::Duration::from_secs(timeout_secs),
        listener.accept(),
    )
    .await
    .map_err(|_| OAuthError::StateExpired)?
    .map_err(|e| OAuthError::Loopback(e.to_string()))?;

    let (mut stream, _) = accept_res;
    let mut buf = [0u8; 4096];
    let n = stream
        .read(&mut buf)
        .await
        .map_err(|e| OAuthError::Loopback(e.to_string()))?;
    let req_text = String::from_utf8_lossy(&buf[..n]);
    let request_line = req_text.lines().next().unwrap_or("");
    let path_and_query = request_line.split_whitespace().nth(1).unwrap_or("/");

    let full_url = Url::parse(&format!("http://127.0.0.1:{port}{path_and_query}"))
        .map_err(|e| OAuthError::Loopback(e.to_string()))?;

    if full_url.path() != parsed.path() {
        let _ = write_callback_html(&mut stream, false, "Unexpected callback path.").await;
        return Err(OAuthError::RedirectUriMismatch);
    }

    let mut code = None;
    let mut state = None;
    let mut error = None;
    let mut error_desc = None;

    for (k, v) in full_url.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => state = Some(v.into_owned()),
            "error" => error = Some(v.into_owned()),
            "error_description" => error_desc = Some(v.into_owned()),
            _ => {}
        }
    }

    if let Some(err) = error {
        let msg = error_desc.unwrap_or(err);
        let _ = write_callback_html(&mut stream, false, &msg).await;
        return Err(OAuthError::RemoteDenied(msg));
    }

    let (Some(code), Some(state)) = (code, state) else {
        let _ = write_callback_html(&mut stream, false, "Missing code or state parameter.").await;
        return Err(OAuthError::InvalidState);
    };

    let _ = write_callback_html(
        &mut stream,
        true,
        "Discord authorization succeeded. Return to JABAZ Queue Joiner.",
    )
    .await;

    Ok(OAuthCallbackPayload { code, state })
}

async fn write_callback_html(
    stream: &mut tokio::net::TcpStream,
    success: bool,
    message: &str,
) -> std::io::Result<()> {
    let title = if success {
        "JABAZ Authorization Complete"
    } else {
        "JABAZ Authorization Failed"
    };
    let accent = if success { "#22d3ee" } else { "#f43f5e" };
    let body = format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><title>{title}</title>
<style>body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#07050e;color:#f4f0ff;font-family:system-ui,-apple-system,sans-serif}}
.card{{max-width:440px;padding:32px;border-radius:16px;background:rgba(21,13,42,.85);border:1px solid {accent};box-shadow:0 24px 64px rgba(0,0,0,.6)}}
h1{{margin:0 0 12px;font-size:20px;color:{accent}}}p{{margin:0;line-height:1.5;color:#cbd5e1}}</style></head>
<body><div class="card"><h1>{title}</h1><p>{message}</p></div></body></html>"#
    );
    let resp = format!(
        "HTTP/1.1 {} OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        if success { "200" } else { "400" },
        body.len(),
        body
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await
}
