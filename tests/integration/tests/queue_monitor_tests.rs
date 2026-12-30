use jabaz_discord::{parse_discord_message_value, sanitize_bot_token, GatewayError};
use jabaz_models::{MonitorConfig, MonitorSourceMode, QueueDestinationKind, QueueStatus};
use jabaz_queue_monitor::{
    compute_reconnect_backoff_ms, AnnouncementPayload, EvaluationOutcome, FilterReason,
    QueueDetectionEngine,
};
use serde_json::json;

fn base_config() -> MonitorConfig {
    MonitorConfig {
        guild_id: "111111111111111111".into(),
        channel_id: "222222222222222222".into(),
        allowed_domains: vec!["queue.jabaz.io".into()],
        dedup_window_secs: 300,
        ..MonitorConfig::default()
    }
}

#[test]
fn detects_queue_open_and_prioritizes_component_url() {
    let mut engine = QueueDetectionEngine::new(base_config());
    let now = 1_700_000_000_000i64;
    let payload = AnnouncementPayload {
        guild_id: "111111111111111111".into(),
        channel_id: "222222222222222222".into(),
        message_id: "9001".into(),
        author_id: Some("333333333333333333".into()),
        author_name: Some("QueueBot".into()),
        author_is_bot: true,
        content: "The queue is now open! Fallback: https://queue.jabaz.io/fallback".into(),
        embed_titles: vec!["Event Queue".into()],
        embed_descriptions: vec![],
        embed_urls: vec!["https://queue.jabaz.io/embed".into()],
        component_urls: vec!["https://queue.jabaz.io/join".into()],
        timestamp_epoch_ms: now - 100,
        source_mode: MonitorSourceMode::BotRelay,
    };

    match engine.evaluate(&payload, now) {
        EvaluationOutcome::Accepted(evt) => {
            assert_eq!(evt.status, QueueStatus::Open);
            assert_eq!(evt.destination_kind, QueueDestinationKind::DiscordInteraction);
            assert_eq!(
                evt.destination_url.as_deref(),
                Some("https://queue.jabaz.io/join")
            );
            assert_eq!(engine.current_status(), QueueStatus::Open);
        }
        other => panic!("Expected Accepted event, got {other:?}"),
    }
}

#[test]
fn prevents_duplicate_events_and_allows_reopen_after_close() {
    let mut engine = QueueDetectionEngine::new(base_config());
    let now = 1_700_000_000_000i64;
    let open1 = AnnouncementPayload {
        guild_id: "111111111111111111".into(),
        channel_id: "222222222222222222".into(),
        message_id: "9101".into(),
        author_id: None,
        author_name: None,
        author_is_bot: true,
        content: "Queue opened! https://queue.jabaz.io/enter".into(),
        embed_titles: vec![],
        embed_descriptions: vec![],
        embed_urls: vec![],
        component_urls: vec![],
        timestamp_epoch_ms: now,
        source_mode: MonitorSourceMode::BotRelay,
    };

    assert!(matches!(
        engine.evaluate(&open1, now),
        EvaluationOutcome::Accepted(_)
    ));
    // Exact duplicate replay
    assert!(matches!(
        engine.evaluate(&open1, now + 1_000),
        EvaluationOutcome::DuplicateSuppressed { .. }
    ));
    // Different message_id reposting same open URL within dedup window -> suppressed
    let mut open_repost = open1.clone();
    open_repost.message_id = "9102".into();
    assert!(matches!(
        engine.evaluate(&open_repost, now + 5_000),
        EvaluationOutcome::DuplicateSuppressed { .. }
    ));

    // Queue closes
    let close_msg = AnnouncementPayload {
        message_id: "9103".into(),
        content: "Queue closed for now.".into(),
        ..open1.clone()
    };
    match engine.evaluate(&close_msg, now + 10_000) {
        EvaluationOutcome::Accepted(evt) => assert_eq!(evt.status, QueueStatus::Closed),
        other => panic!("Expected close event, got {other:?}"),
    }

    // Subsequent open event after close IS accepted
    let open2 = AnnouncementPayload {
        message_id: "9104".into(),
        ..open1
    };
    assert!(matches!(
        engine.evaluate(&open2, now + 20_000),
        EvaluationOutcome::Accepted(_)
    ));
}

#[test]
fn filters_invalid_unsafe_and_negated_events() {
    let mut engine = QueueDetectionEngine::new(base_config());
    let now = 1_700_000_000_000i64;

    // Negation guard: "not open" must resolve to Closed, NOT Open!
    let negated = AnnouncementPayload {
        guild_id: "111111111111111111".into(),
        channel_id: "222222222222222222".into(),
        message_id: "9201".into(),
        author_id: None,
        author_name: None,
        author_is_bot: true,
        content: "The queue is NOT open right now.".into(),
        embed_titles: vec![],
        embed_descriptions: vec![],
        embed_urls: vec![],
        component_urls: vec![],
        timestamp_epoch_ms: now,
        source_mode: MonitorSourceMode::BotRelay,
    };
    match engine.evaluate(&negated, now) {
        EvaluationOutcome::Accepted(evt) => assert_eq!(evt.status, QueueStatus::Closed),
        other => panic!("Expected Closed, got {other:?}"),
    }

    // Wrong guild filtered
    let wrong_guild = AnnouncementPayload {
        guild_id: "999999999999999999".into(),
        message_id: "9202".into(),
        content: "Queue open! https://queue.jabaz.io/x".into(),
        ..negated.clone()
    };
    assert!(matches!(
        engine.evaluate(&wrong_guild, now),
        EvaluationOutcome::Filtered(FilterReason::GuildMismatch { .. })
    ));

    // Unsafe javascript: or disallowed domain filtered
    let unsafe_url = AnnouncementPayload {
        message_id: "9203".into(),
        content: "Queue open! javascript:alert(1)".into(),
        ..negated.clone()
    };
    assert!(matches!(
        engine.evaluate(&unsafe_url, now),
        EvaluationOutcome::Filtered(FilterReason::InvalidOrMissingDestination(_))
    ));

    let disallowed_domain = AnnouncementPayload {
        message_id: "9204".into(),
        content: "Queue open! https://phishing.bad/steal".into(),
        ..negated.clone()
    };
    assert!(matches!(
        engine.evaluate(&disallowed_domain, now),
        EvaluationOutcome::Filtered(FilterReason::InvalidOrMissingDestination(_))
    ));

    // Stale (> 24h) filtered
    let stale = AnnouncementPayload {
        message_id: "9205".into(),
        content: "Queue open! https://queue.jabaz.io/old".into(),
        timestamp_epoch_ms: now - 90_000_000,
        ..negated
    };
    assert!(matches!(
        engine.evaluate(&stale, now),
        EvaluationOutcome::Filtered(FilterReason::StaleEvent)
    ));
}

#[test]
fn parses_discord_gateway_dispatch_and_rejects_user_tokens() {
    let cfg = base_config();
    let msg_json = json!({
        "id": "999000111222333444",
        "guild_id": "111111111111111111",
        "channel_id": "222222222222222222",
        "content": "Queue is open!",
        "timestamp": "2026-12-30T20:00:00+00:00",
        "author": { "id": "4444", "username": "EventBot", "bot": true },
        "embeds": [{ "title": "Main Queue", "url": "https://queue.jabaz.io/main" }],
        "components": [{ "type": 1, "components": [{ "type": 2, "style": 5, "url": "https://queue.jabaz.io/btn" }] }]
    });
    let parsed = parse_discord_message_value(&msg_json, &cfg).expect("parsed message");
    assert_eq!(parsed.component_urls, vec!["https://queue.jabaz.io/btn"]);
    assert_eq!(parsed.embed_urls, vec!["https://queue.jabaz.io/main"]);

    // User MFA token must be rejected
    assert!(matches!(
        sanitize_bot_token("mfa.abcdefghijklmnop1234567890"),
        Err(GatewayError::ProhibitedTokenFormat)
    ));

    // Reconnect backoff stays bounded
    assert!(compute_reconnect_backoff_ms(0, 1000, 30000, 0) >= 1000);
    assert!(compute_reconnect_backoff_ms(12, 1000, 30000, 9999) <= 30000);
}
