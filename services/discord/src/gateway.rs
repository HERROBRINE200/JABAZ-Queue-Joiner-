use chrono::DateTime;
use futures_util::{SinkExt, StreamExt};
use jabaz_models::{
    redact_secrets, validate_snowflake, MonitorConfig, MonitorConnectionState, MonitorSourceMode,
};
use jabaz_queue_monitor::{compute_reconnect_backoff_ms, AnnouncementPayload};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Instant;
use thiserror::Error;
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub const DISCORD_GATEWAY_URL: &str = "wss://gateway.discord.gg/?v=10&encoding=json";
pub const DISCORD_API_BASE: &str = "https://discord.com/api/v10";

// GUILDS (1<<0) | GUILD_MESSAGES (1<<9) | MESSAGE_CONTENT (1<<15)
pub const AUTHORIZED_BOT_INTENTS: u64 = (1 << 0) | (1 << 9) | (1 << 15);

#[derive(Debug, Error)]
pub enum GatewayError {
    #[error("Bot token is required for direct Discord Gateway monitoring")]
    MissingBotToken,
    #[error("User tokens / self-botting are strictly prohibited; configure an authorized Bot token")]
    ProhibitedTokenFormat,
    #[error("Discord Gateway authentication failed (HTTP/WS 4004): check bot token")]
    AuthenticationFailed,
    #[error("Discord Gateway rejected intents (WS 4014): enable MESSAGE CONTENT INTENT in Discord Developer Portal")]
    DisallowedIntents,
    #[error("Discord API error: {0}")]
    Api(String),
}

#[derive(Debug, Clone)]
pub enum GatewayEvent {
    StateChanged(MonitorConnectionState, String),
    Announcement(AnnouncementPayload),
    RateLimitNotice { retry_after_ms: u64, scope: String },
    FatalError(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotChannelDiagnostic {
    pub reachable: bool,
    pub bot_username: Option<String>,
    pub guild_name: Option<String>,
    pub channel_name: Option<String>,
    pub latency_ms: u64,
    pub detail: String,
}

/// Validates that a supplied credential is an explicit Bot token (never password/user automation).
pub fn sanitize_bot_token(raw: &str) -> Result<String, GatewayError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(GatewayError::MissingBotToken);
    }
    let without_prefix = trimmed
        .strip_prefix("Bot ")
        .or_else(|| trimmed.strip_prefix("bot "))
        .unwrap_or(trimmed)
        .trim();

    if without_prefix.len() < 24 || without_prefix.contains(' ') {
        return Err(GatewayError::ProhibitedTokenFormat);
    }
    // User MFA/legacy tokens often carry explicit `mfa.` prefix; reject immediately.
    if without_prefix.starts_with("mfa.") {
        return Err(GatewayError::ProhibitedTokenFormat);
    }
    Ok(without_prefix.to_string())
}

pub async fn probe_discord_gateway_rest(http: &reqwest::Client) -> Result<u64, GatewayError> {
    let start = Instant::now();
    let resp = http
        .get(format!("{DISCORD_API_BASE}/gateway"))
        .send()
        .await
        .map_err(|e| GatewayError::Api(redact_secrets(&e.to_string())))?;
    let latency_ms = start.elapsed().as_millis() as u64;
    if !resp.status().is_success() {
        return Err(GatewayError::Api(format!(
            "Discord REST /gateway returned {}",
            resp.status()
        )));
    }
    Ok(latency_ms)
}

pub async fn verify_bot_channel_access(
    http: &reqwest::Client,
    raw_bot_token: &str,
    guild_id: &str,
    channel_id: &str,
) -> Result<BotChannelDiagnostic, GatewayError> {
    let token = sanitize_bot_token(raw_bot_token)?;
    if !guild_id.trim().is_empty() {
        validate_snowflake(guild_id).map_err(|e| GatewayError::Api(e.to_string()))?;
    }
    if !channel_id.trim().is_empty() {
        validate_snowflake(channel_id).map_err(|e| GatewayError::Api(e.to_string()))?;
    }

    let start = Instant::now();
    let auth_header = format!("Bot {token}");

    let me_resp = http
        .get(format!("{DISCORD_API_BASE}/users/@me"))
        .header("Authorization", &auth_header)
        .send()
        .await
        .map_err(|e| GatewayError::Api(redact_secrets(&e.to_string())))?;

    if me_resp.status().as_u16() == 401 {
        return Err(GatewayError::AuthenticationFailed);
    }
    if !me_resp.status().is_success() {
        return Err(GatewayError::Api(format!(
            "Bot identity check failed ({})",
            me_resp.status()
        )));
    }
    let me_json: Value = me_resp
        .json()
        .await
        .map_err(|e| GatewayError::Api(e.to_string()))?;
    let bot_username = me_json
        .get("username")
        .and_then(Value::as_str)
        .map(ToString::to_string);

    let mut guild_name = None;
    if !guild_id.trim().is_empty() {
        let g_resp = http
            .get(format!("{DISCORD_API_BASE}/guilds/{}", guild_id.trim()))
            .header("Authorization", &auth_header)
            .send()
            .await
            .map_err(|e| GatewayError::Api(redact_secrets(&e.to_string())))?;
        if g_resp.status().is_success() {
            let g_json: Value = g_resp.json().await.unwrap_or(Value::Null);
            guild_name = g_json.get("name").and_then(Value::as_str).map(ToString::to_string);
        } else {
            return Ok(BotChannelDiagnostic {
                reachable: false,
                bot_username,
                guild_name: None,
                channel_name: None,
                latency_ms: start.elapsed().as_millis() as u64,
                detail: format!(
                    "Bot cannot access guild {} (HTTP {}). Ensure the bot is invited to this server.",
                    guild_id.trim(),
                    g_resp.status()
                ),
            });
        }
    }

    let mut channel_name = None;
    if !channel_id.trim().is_empty() {
        let c_resp = http
            .get(format!("{DISCORD_API_BASE}/channels/{}", channel_id.trim()))
            .header("Authorization", &auth_header)
            .send()
            .await
            .map_err(|e| GatewayError::Api(redact_secrets(&e.to_string())))?;
        if c_resp.status().is_success() {
            let c_json: Value = c_resp.json().await.unwrap_or(Value::Null);
            channel_name = c_json.get("name").and_then(Value::as_str).map(ToString::to_string);
        } else {
            return Ok(BotChannelDiagnostic {
                reachable: false,
                bot_username,
                guild_name,
                channel_name: None,
                latency_ms: start.elapsed().as_millis() as u64,
                detail: format!(
                    "Bot lacks View Channel permission on channel {} (HTTP {}).",
                    channel_id.trim(),
                    c_resp.status()
                ),
            });
        }
    }

    Ok(BotChannelDiagnostic {
        reachable: true,
        bot_username,
        guild_name,
        channel_name,
        latency_ms: start.elapsed().as_millis() as u64,
        detail: "Authorized bot verified for configured guild and channel.".into(),
    })
}

pub async fn run_authorized_bot_gateway(
    bot_token: String,
    config: MonitorConfig,
    tx: mpsc::Sender<GatewayEvent>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let clean_token = match sanitize_bot_token(&bot_token) {
        Ok(t) => t,
        Err(e) => {
            let _ = tx.send(GatewayEvent::FatalError(e.to_string())).await;
            return;
        }
    };

    let mut attempt: u32 = 0;
    let mut session_id: Option<String> = None;
    let mut resume_url: Option<String> = None;
    let mut last_sequence: Option<u64> = None;

    loop {
        if *shutdown_rx.borrow() {
            let _ = tx
                .send(GatewayEvent::StateChanged(
                    MonitorConnectionState::Idle,
                    "Monitor stopped".into(),
                ))
                .await;
            break;
        }

        let target_ws = resume_url
            .clone()
            .unwrap_or_else(|| DISCORD_GATEWAY_URL.to_string());
        let state_label = if attempt == 0 {
            MonitorConnectionState::Connecting
        } else {
            MonitorConnectionState::Reconnecting
        };
        let _ = tx
            .send(GatewayEvent::StateChanged(
                state_label,
                format!("Connecting to Discord Gateway (attempt {})", attempt + 1),
            ))
            .await;

        match connect_async(&target_ws).await {
            Ok((ws_stream, _)) => {
                let (mut write, mut read) = ws_stream.split();
                let mut heartbeat_interval_ms: u64 = 41250;
                let mut next_hb = tokio::time::interval(std::time::Duration::from_millis(heartbeat_interval_ms));
                let mut identified = false;

                loop {
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                let _ = write.send(Message::Close(None)).await;
                                let _ = tx.send(GatewayEvent::StateChanged(MonitorConnectionState::Idle, "Stopped".into())).await;
                                return;
                            }
                        }
                        _ = next_hb.tick(), if identified => {
                            let payload = json!({ "op": 1, "d": last_sequence });
                            if write.send(Message::Text(payload.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                        msg = read.next() => {
                            let Some(Ok(frame)) = msg else {
                                break;
                            };
                            match frame {
                                Message::Text(txt) => {
                                    let Ok(val) = serde_json::from_str::<Value>(&txt) else {
                                        continue;
                                    };
                                    if let Some(s) = val.get("s").and_then(Value::as_u64) {
                                        last_sequence = Some(s);
                                    }
                                    let op = val.get("op").and_then(Value::as_u64).unwrap_or(99);
                                    match op {
                                        10 => {
                                            // HELLO
                                            heartbeat_interval_ms = val
                                                .pointer("/d/heartbeat_interval")
                                                .and_then(Value::as_u64)
                                                .unwrap_or(41250)
                                                .max(5000);
                                            next_hb = tokio::time::interval(std::time::Duration::from_millis(heartbeat_interval_ms));
                                            next_hb.tick().await;

                                            let auth_frame = if let (Some(sid), Some(seq)) = (&session_id, last_sequence) {
                                                json!({
                                                    "op": 6,
                                                    "d": {
                                                        "token": clean_token,
                                                        "session_id": sid,
                                                        "seq": seq
                                                    }
                                                })
                                            } else {
                                                json!({
                                                    "op": 2,
                                                    "d": {
                                                        "token": clean_token,
                                                        "intents": AUTHORIZED_BOT_INTENTS,
                                                        "properties": {
                                                            "os": std::env::consts::OS,
                                                            "browser": "jabaz-queue-joiner",
                                                            "device": "jabaz-queue-joiner"
                                                        }
                                                    }
                                                })
                                            };

                                            if write.send(Message::Text(auth_frame.to_string().into())).await.is_err() {
                                                break;
                                            }
                                            identified = true;
                                        }
                                        1 => {
                                            // Heartbeat request
                                            let payload = json!({ "op": 1, "d": last_sequence });
                                            let _ = write.send(Message::Text(payload.to_string().into())).await;
                                        }
                                        7 => {
                                            // Reconnect requested by Discord
                                            let _ = tx.send(GatewayEvent::StateChanged(
                                                MonitorConnectionState::Reconnecting,
                                                "Discord Gateway requested reconnect".into()
                                            )).await;
                                            break;
                                        }
                                        9 => {
                                            // Invalid session
                                            let resumable = val.get("d").and_then(Value::as_bool).unwrap_or(false);
                                            if !resumable {
                                                session_id = None;
                                                last_sequence = None;
                                                resume_url = None;
                                            }
                                            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                                            break;
                                        }
                                        0 => {
                                            let event_name = val.get("t").and_then(Value::as_str).unwrap_or("");
                                            if event_name == "READY" {
                                                attempt = 0;
                                                session_id = val.pointer("/d/session_id").and_then(Value::as_str).map(ToString::to_string);
                                                if let Some(rurl) = val.pointer("/d/resume_gateway_url").and_then(Value::as_str) {
                                                    resume_url = Some(format!("{rurl}/?v=10&encoding=json"));
                                                }
                                                let _ = tx.send(GatewayEvent::StateChanged(
                                                    MonitorConnectionState::Active,
                                                    "Discord Bot Gateway active".into()
                                                )).await;
                                            } else if event_name == "RESUMED" {
                                                attempt = 0;
                                                let _ = tx.send(GatewayEvent::StateChanged(
                                                    MonitorConnectionState::Active,
                                                    "Discord Bot Gateway session resumed".into()
                                                )).await;
                                            } else if event_name == "MESSAGE_CREATE" || event_name == "MESSAGE_UPDATE" {
                                                if let Some(d) = val.get("d") {
                                                    if let Some(payload) = parse_discord_message_value(d, &config) {
                                                        let _ = tx.send(GatewayEvent::Announcement(payload)).await;
                                                    }
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                Message::Close(frame_opt) => {
                                    if let Some(cf) = frame_opt {
                                        let code = u16::from(cf.code);
                                        if code == 4004 {
                                            let _ = tx.send(GatewayEvent::FatalError(GatewayError::AuthenticationFailed.to_string())).await;
                                            return;
                                        }
                                        if code == 4014 {
                                            let _ = tx.send(GatewayEvent::FatalError(GatewayError::DisallowedIntents.to_string())).await;
                                            return;
                                        }
                                    }
                                    break;
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            Err(e) => {
                let _ = tx
                    .send(GatewayEvent::StateChanged(
                        MonitorConnectionState::Reconnecting,
                        format!("Gateway connection failed: {}", redact_secrets(&e.to_string())),
                    ))
                    .await;
            }
        }

        attempt = attempt.saturating_add(1);
        let delay_ms = compute_reconnect_backoff_ms(
            attempt,
            config.reconnect_base_delay_ms,
            config.reconnect_max_delay_ms,
            (chrono::Utc::now().timestamp_millis() as u64) & 0xFFFF,
        );
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    return;
                }
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(delay_ms)) => {}
        }
    }
}

pub fn parse_discord_message_value(
    d: &Value,
    config: &MonitorConfig,
) -> Option<AnnouncementPayload> {
    let message_id = d.get("id").and_then(Value::as_str)?.to_string();
    let channel_id = d.get("channel_id").and_then(Value::as_str)?.to_string();
    let guild_id = d
        .get("guild_id")
        .and_then(Value::as_str)
        .unwrap_or(&config.guild_id)
        .to_string();

    if !config.guild_id.trim().is_empty() && guild_id != config.guild_id.trim() {
        return None;
    }
    if !config.channel_id.trim().is_empty() && channel_id != config.channel_id.trim() {
        return None;
    }

    let content = d
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    let author_id = d
        .pointer("/author/id")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let author_name = d
        .pointer("/author/username")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let author_is_bot = d
        .pointer("/author/bot")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let mut embed_titles = Vec::new();
    let mut embed_descriptions = Vec::new();
    let mut embed_urls = Vec::new();

    if let Some(embeds) = d.get("embeds").and_then(Value::as_array) {
        for emb in embeds {
            if let Some(t) = emb.get("title").and_then(Value::as_str) {
                embed_titles.push(t.to_string());
            }
            if let Some(desc) = emb.get("description").and_then(Value::as_str) {
                embed_descriptions.push(desc.to_string());
            }
            if let Some(u) = emb.get("url").and_then(Value::as_str) {
                embed_urls.push(u.to_string());
            }
            if let Some(fields) = emb.get("fields").and_then(Value::as_array) {
                for f in fields {
                    if let Some(val) = f.get("value").and_then(Value::as_str) {
                        embed_descriptions.push(val.to_string());
                    }
                }
            }
        }
    }

    let mut component_urls = Vec::new();
    if let Some(rows) = d.get("components").and_then(Value::as_array) {
        for row in rows {
            if let Some(comps) = row.get("components").and_then(Value::as_array) {
                for comp in comps {
                    if let Some(u) = comp.get("url").and_then(Value::as_str) {
                        component_urls.push(u.to_string());
                    }
                }
            }
        }
    }

    let timestamp_epoch_ms = d
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(|ts| DateTime::parse_from_rfc3339(ts).ok())
        .map(|dt| dt.timestamp_millis())
        .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());

    Some(AnnouncementPayload {
        guild_id,
        channel_id,
        message_id,
        author_id,
        author_name,
        author_is_bot,
        content,
        embed_titles,
        embed_descriptions,
        embed_urls,
        component_urls,
        timestamp_epoch_ms,
        source_mode: MonitorSourceMode::DirectBotGateway,
    })
}
