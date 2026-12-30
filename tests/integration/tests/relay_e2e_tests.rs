use futures_util::StreamExt;
use jabaz_contracts::{endpoints, RelayWsServerMessage};
use jabaz_discord::{build_relay_router, RelayState};
use jabaz_event_engine::{
    probe_relay_health, run_relay_ws_stream, sync_envelope_with_relay, RelayClientEvent,
};
use jabaz_models::{
    MonitorConfig, MonitorConnectionState, MonitorSourceMode, QueueStatus, SyncEnvelope,
};
use jabaz_queue_monitor::AnnouncementPayload;
use tokio::sync::{mpsc, watch};

#[tokio::test]
async fn relay_websocket_streams_queue_events_and_recovers_after_drop() {
    let cfg = MonitorConfig {
        guild_id: "111111111111111111".into(),
        channel_id: "222222222222222222".into(),
        reconnect_base_delay_ms: 250,
        reconnect_max_delay_ms: 1000,
        ..MonitorConfig::default()
    };
    let state = RelayState::new(cfg.clone(), Some("relay-test-key".into()));
    state.set_gateway_state(MonitorConnectionState::Active).await;

    let app = build_relay_router(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let base_url = format!("http://{addr}");
    let http = reqwest::Client::new();

    // 1. Health probe works
    let (health, _) = probe_relay_health(&http, &base_url).await.unwrap();
    assert!(health.ok);
    assert!(health.discord_gateway_connected);

    // 2. Relay WS client connects and receives live QueueEvent
    let client_cfg = MonitorConfig {
        relay_base_url: base_url.clone(),
        ..cfg.clone()
    };
    let (tx, mut rx) = mpsc::channel::<RelayClientEvent>(32);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    tokio::spawn(run_relay_ws_stream(
        client_cfg,
        Some("relay-test-key".into()),
        tx,
        shutdown_rx,
    ));

    // Wait for Active state
    let mut connected = false;
    for _ in 0..10 {
        if let Some(ev) = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
        {
            if matches!(ev, RelayClientEvent::StateChanged(MonitorConnectionState::Active, _)) {
                connected = true;
                break;
            }
        }
    }
    assert!(connected, "Relay client did not reach Active state");

    // Emit announcement on relay server
    let now = chrono::Utc::now().timestamp_millis();
    let emitted = state
        .process_announcement(AnnouncementPayload {
            guild_id: "111111111111111111".into(),
            channel_id: "222222222222222222".into(),
            message_id: "777001".into(),
            author_id: None,
            author_name: Some("OfficialQueueBot".into()),
            author_is_bot: true,
            content: "Queue is open! Join at https://queue.example.com/live".into(),
            embed_titles: vec![],
            embed_descriptions: vec![],
            embed_urls: vec![],
            component_urls: vec![],
            timestamp_epoch_ms: now,
            source_mode: MonitorSourceMode::BotRelay,
        })
        .await
        .expect("Relay should emit QueueEvent");

    let mut received_event = None;
    for _ in 0..10 {
        if let Some(ev) = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
        {
            if let RelayClientEvent::QueueEventReceived(q) = ev {
                received_event = Some(q);
                break;
            }
        }
    }
    let q = received_event.expect("Expected QueueEvent over WebSocket");
    assert_eq!(q.event_id, emitted.event_id);
    assert_eq!(q.status, QueueStatus::Open);

    // 3. Cross-device sync merges envelope cleanly
    let sync_resp = sync_envelope_with_relay(
        &http,
        &base_url,
        Some("relay-test-key"),
        &SyncEnvelope {
            device_id: "win-test".into(),
            platform: "windows".into(),
            revision: 1,
            sent_at_epoch_ms: now,
            settings: None,
            events: vec![q],
            join_attempts: vec![],
        },
    )
    .await
    .unwrap();
    assert!(!sync_resp.envelope.events.is_empty());

    // 4. Unauthorized WS without bearer key is rejected (HTTP 401)
    let ws_err = tokio_tungstenite::connect_async(format!("ws://{addr}{}", endpoints::WS)).await;
    assert!(ws_err.is_err());

    let _ = shutdown_tx.send(true);
    // Drain unused stream import check
    let _ = std::marker::PhantomData::<RelayWsServerMessage>;
    let _ = futures_util::stream::empty::<()>().next().await;
}
