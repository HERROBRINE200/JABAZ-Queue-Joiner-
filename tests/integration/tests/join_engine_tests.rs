use axum::{http::StatusCode, routing::post, Json, Router};
use jabaz_event_engine::{DestinationOpener, JoinCoordinator, SqliteRepository};
use jabaz_models::{
    AppSettings, JoinStatus, MonitorSourceMode, QueueDestinationKind, QueueEvent, QueueStatus,
};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

struct SpyOpener {
    opened: Arc<AtomicUsize>,
}

impl DestinationOpener for SpyOpener {
    fn open_url(&self, _url: &str) -> Result<(), String> {
        self.opened.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

fn sample_open_event(id: &str, key: &str, url: &str) -> QueueEvent {
    QueueEvent {
        event_id: id.into(),
        idempotency_key: key.into(),
        guild_id: "111111111111111111".into(),
        channel_id: "222222222222222222".into(),
        message_id: id.into(),
        author_id: None,
        author_name: None,
        status: QueueStatus::Open,
        title: "Queue Opened".into(),
        raw_excerpt: "Queue open!".into(),
        destination_kind: QueueDestinationKind::OfficialUrl,
        destination_url: Some(url.into()),
        confidence_score: 0.96,
        source_mode: MonitorSourceMode::BotRelay,
        detected_at_epoch_ms: 1_700_000_000_000,
        source_timestamp_epoch_ms: 1_700_000_000_000,
        duplicate_suppressed_count: 0,
    }
}

#[tokio::test]
async fn join_state_lifecycle_prevents_duplicates_and_enforces_cooldown() {
    let repo = SqliteRepository::open_in_memory().unwrap();
    let coord = JoinCoordinator::new(repo.clone());
    let opened = Arc::new(AtomicUsize::new(0));
    let opener = SpyOpener {
        opened: opened.clone(),
    };

    let mut settings = AppSettings::default();
    settings.auto_join.enabled = true;
    settings.auto_join.auto_open_url = true;
    settings.auto_join.cooldown_seconds = 30;
    settings.auto_join.prevent_duplicates = true;

    let evt1 = sample_open_event("evt-1", "key-1", "https://queue.example.com/1");
    let now = 1_700_000_000_000i64;

    let a1 = coord
        .handle_queue_event(&evt1, &settings, None, &opener, false, now)
        .await;
    assert_eq!(a1.status, JoinStatus::OpenedDestination);
    assert_eq!(opened.load(Ordering::SeqCst), 1);

    // Same idempotency_key must be prevented as duplicate
    let a2 = coord
        .handle_queue_event(&evt1, &settings, None, &opener, false, now + 40_000)
        .await;
    assert_eq!(a2.status, JoinStatus::DuplicatePrevented);
    assert_eq!(opened.load(Ordering::SeqCst), 1);

    // Different opening within 30s cooldown -> CooldownSkipped
    let evt2 = sample_open_event("evt-2", "key-2", "https://queue.example.com/2");
    let a3 = coord
        .handle_queue_event(&evt2, &settings, None, &opener, false, now + 10_000)
        .await;
    assert_eq!(a3.status, JoinStatus::CooldownSkipped);
    assert_eq!(opened.load(Ordering::SeqCst), 1);

    // After cooldown expires -> succeeds
    let a4 = coord
        .handle_queue_event(&evt2, &settings, None, &opener, false, now + 35_000)
        .await;
    assert_eq!(a4.status, JoinStatus::OpenedDestination);
    assert_eq!(opened.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn operator_api_handles_success_and_429_rate_limit() {
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_srv = calls.clone();
    let app = Router::new().route(
        "/join",
        post(move || {
            let calls_inner = calls_srv.clone();
            async move {
                let n = calls_inner.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    (
                        StatusCode::OK,
                        Json(serde_json::json!({ "accepted": true })),
                    )
                } else {
                    (
                        StatusCode::TOO_MANY_REQUESTS,
                        Json(serde_json::json!({ "error": "rate_limited" })),
                    )
                }
            }
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let repo = SqliteRepository::open_in_memory().unwrap();
    let coord = JoinCoordinator::new(repo);
    let opener = SpyOpener {
        opened: Arc::new(AtomicUsize::new(0)),
    };

    let mut settings = AppSettings::default();
    settings.auto_join.enabled = true;
    settings.auto_join.auto_open_url = false;
    settings.auto_join.use_operator_api = true;
    settings.auto_join.operator_api_url = Some(format!("http://{addr}/join"));
    settings.auto_join.cooldown_seconds = 1;

    let evt1 = sample_open_event("evt-api-1", "key-api-1", "https://queue.example.com/a");
    let now = 1_700_000_000_000i64;
    let res1 = coord
        .handle_queue_event(&evt1, &settings, Some("op-secret-tok"), &opener, false, now)
        .await;
    assert_eq!(res1.status, JoinStatus::ApiSubmitted);
    assert_eq!(res1.http_status, Some(200));

    // Next call gets 429, triggering rate-limit backoff
    let evt2 = sample_open_event("evt-api-2", "key-api-2", "https://queue.example.com/b");
    let res2 = coord
        .handle_queue_event(
            &evt2,
            &settings,
            Some("op-secret-tok"),
            &opener,
            false,
            now + 5_000,
        )
        .await;
    assert_eq!(res2.status, JoinStatus::Failed);
    assert_eq!(res2.http_status, Some(429));

    // Third call immediately after 429 is held back without hitting server
    let evt3 = sample_open_event("evt-api-3", "key-api-3", "https://queue.example.com/c");
    let res3 = coord
        .handle_queue_event(
            &evt3,
            &settings,
            Some("op-secret-tok"),
            &opener,
            false,
            now + 6_000,
        )
        .await;
    assert_eq!(res3.status, JoinStatus::CooldownSkipped);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}
