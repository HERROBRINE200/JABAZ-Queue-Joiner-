use jabaz_discord::{
    compute_pkce_s256, evaluate_session_lifecycle, OAuthError, OAuthStateStore,
};
use jabaz_models::{
    redact_secrets, validate_redirect_uri, validate_snowflake, AuthConnectionState,
    AuthSessionSummary, DiscordUserProfile,
};

#[test]
fn oauth_state_validation_and_replay_protection() {
    let mut store = OAuthStateStore::new();
    let now = 1_700_000_000_000i64;
    let redirect = "http://127.0.0.1:49215/oauth/callback";
    let (challenge, url) = store
        .create_challenge(
            "123456789012345678",
            redirect,
            vec!["identify".into(), "messages.read".into()], // messages.read must be stripped
            now,
        )
        .expect("challenge creation");

    assert_eq!(challenge.scopes, vec!["identify".to_string()]);
    assert!(url.contains("code_challenge_method=S256"));
    assert_eq!(
        challenge.code_challenge,
        compute_pkce_s256(&challenge.code_verifier)
    );

    // Wrong state rejected (CSRF)
    let bad = store.validate_and_consume("tampered-state", redirect, now + 5_000);
    assert!(matches!(bad, Err(OAuthError::StateMismatch)));

    // Wrong redirect URI rejected
    let wrong_redir = store.validate_and_consume(
        &challenge.state,
        "http://127.0.0.1:9999/oauth/callback",
        now + 5_000,
    );
    assert!(matches!(wrong_redir, Err(OAuthError::RedirectUriMismatch)));

    // Valid consumption succeeds once
    let ok = store
        .validate_and_consume(&challenge.state, redirect, now + 10_000)
        .expect("valid state");
    assert_eq!(ok.code_verifier, challenge.code_verifier);

    // Replay blocked
    let replay = store.validate_and_consume(&challenge.state, redirect, now + 11_000);
    assert!(matches!(replay, Err(OAuthError::StateAlreadyUsed)));
}

#[test]
fn oauth_state_expiration_enforced() {
    let mut store = OAuthStateStore::new();
    let now = 1_700_000_000_000i64;
    let redirect = "http://127.0.0.1:49215/oauth/callback";
    let (challenge, _) = store
        .create_challenge("123456789012345678", redirect, vec![], now)
        .unwrap();

    // 301 seconds later -> expired
    let expired = store.validate_and_consume(&challenge.state, redirect, now + 301_000);
    assert!(matches!(expired, Err(OAuthError::StateExpired)));
}

#[test]
fn input_validation_and_session_lifecycle() {
    assert!(validate_snowflake("123456789012345678").is_ok());
    assert!(validate_snowflake("not-a-snowflake").is_err());
    assert!(validate_redirect_uri("https://evil.example/steal").is_err());
    assert!(validate_redirect_uri("http://127.0.0.1:49215/oauth/callback").is_ok());
    assert!(validate_redirect_uri("jabaz://oauth/callback").is_ok());

    let now = 1_700_000_000_000i64;
    let mut summary = AuthSessionSummary {
        user: Some(DiscordUserProfile {
            id: "123456789012345678".into(),
            username: "jabaz_tester".into(),
            global_name: None,
            avatar: None,
            avatar_url: DiscordUserProfile::compute_avatar_url("123456789012345678", None),
        }),
        expires_at_epoch_ms: Some(now + 3_600_000),
        ..Default::default()
    };
    assert_eq!(
        evaluate_session_lifecycle(&summary, now),
        AuthConnectionState::Connected
    );
    assert_eq!(
        evaluate_session_lifecycle(&summary, now + 3_300_000),
        AuthConnectionState::ExpiringSoon
    );
    assert_eq!(
        evaluate_session_lifecycle(&summary, now + 3_600_001),
        AuthConnectionState::Expired
    );
    summary.user = None;
    assert_eq!(
        evaluate_session_lifecycle(&summary, now),
        AuthConnectionState::Disconnected
    );
}

#[test]
fn secret_redaction_strips_tokens() {
    let raw = "Error Authorization: Bearer supersecrettoken123456 and Bot MTIzNDU2.abcdef.ghijklmnopqrstuvwxyz12345 and ?code=myauthcode999&access_token=tok888";
    let safe = redact_secrets(raw);
    assert!(!safe.contains("supersecrettoken123456"));
    assert!(!safe.contains("myauthcode999"));
    assert!(!safe.contains("tok888"));
    assert!(safe.contains("[REDACTED]"));
}
