use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Query, State,
    },
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use jabaz_contracts::{
    endpoints, RelayEventsResponse, RelayHealthResponse, RelayStatusResponse, RelayWsClientMessage,
    RelayWsServerMessage, SyncResponse,
};
use jabaz_models::{
    AppSettings, JoinAttempt, MonitorConfig, MonitorConnectionState, MonitorSourceMode,
    QueueEvent, QueueStatus, SyncEnvelope,
};
use jabaz_queue_monitor::{AnnouncementPayload, EvaluationOutcome, QueueDetectionEngine};
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use subtle::ConstantTimeEq;
use tokio::sync::{broadcast, RwLock};

#[derive(Clone)]
pub struct RelayState {
    pub inner: Arc<RwLock<RelayInner>>,
    pub tx: broadcast::Sender<RelayWsServerMessage>,
    pub api_key: Option<String>,
    pub started_at_epoch_ms: i64,
}

pub struct RelayInner {
    pub config: MonitorConfig,
    pub engine: QueueDetectionEngine,
    pub monitor_state: MonitorConnectionState,
    pub discord_gateway_connected: bool,
    pub events: VecDeque<QueueEvent>,
    pub join_attempts: HashMap<String, JoinAttempt>,
    pub latest_settings: Option<AppSettings>,
    pub sync_revision: u64,
}

impl RelayState {
    pub fn new(config: MonitorConfig, api_key: Option<String>) -> Self {
        let (tx, _) = broadcast::channel(256);
        let engine = QueueDetectionEngine::new(config.clone());
        Self {
            inner: Arc::new(RwLock::new(RelayInner {
                config,
                engine,
                monitor_state: MonitorConnectionState::Idle,
                discord_gateway_connected: false,
                events: VecDeque::with_capacity(500),
                join_attempts: HashMap::new(),
                latest_settings: None,
                sync_revision: 1,
            })),
            tx,
            api_key: api_key.filter(|k| !k.trim().is_empty()),
            started_at_epoch_ms: chrono::Utc::now().timestamp_millis(),
        }
    }

    pub async fn set_gateway_state(&self, state: MonitorConnectionState) {
        let mut guard = self.inner.write().await;
        guard.monitor_state = state;
        guard.discord_gateway_connected = state == MonitorConnectionState::Active;
        let uptime_secs = ((chrono::Utc::now().timestamp_millis() - self.started_at_epoch_ms).max(0) / 1000) as u64;
        let msg = RelayWsServerMessage::StatusUpdate {
            monitor_state: state,
            queue_status: guard.engine.current_status(),
            uptime_secs,
        };
        drop(guard);
        let _ = self.tx.send(msg);
    }

    pub async fn process_announcement(&self, mut payload: AnnouncementPayload) -> Option<QueueEvent> {
        payload.source_mode = MonitorSourceMode::BotRelay;
        let now = chrono::Utc::now().timestamp_millis();
        let mut guard = self.inner.write().await;
        match guard.engine.evaluate(&payload, now) {
            EvaluationOutcome::Accepted(evt) => {
                guard.events.push_front(evt.clone());
                while guard.events.len() > 500 {
                    guard.events.pop_back();
                }
                guard.sync_revision += 1;
                drop(guard);
                let _ = self.tx.send(RelayWsServerMessage::QueueEvent { event: evt.clone() });
                Some(evt)
            }
            _ => None,
        }
    }

    fn verify_auth(&self, headers: &HeaderMap) -> bool {
        let Some(expected) = &self.api_key else {
            return true;
        };
        let Some(auth) = headers.get("authorization").and_then(|v| v.to_str().ok()) else {
            return false;
        };
        let provided = auth.strip_prefix("Bearer ").unwrap_or(auth).trim();
        let eb = expected.as_bytes();
        let pb = provided.as_bytes();
        eb.len() == pb.len() && bool::from(eb.ct_eq(pb))
    }
}

pub fn build_relay_router(state: RelayState) -> Router {
    Router::new()
        .route(endpoints::HEALTH, get(handle_health))
        .route(endpoints::STATUS, get(handle_status))
        .route(endpoints::EVENTS, get(handle_events))
        .route(endpoints::SYNC, post(handle_sync))
        .route(endpoints::WS, get(handle_ws))
        .with_state(state)
}

async fn handle_health(State(state): State<RelayState>) -> Json<RelayHealthResponse> {
    let guard = state.inner.read().await;
    let now = chrono::Utc::now().timestamp_millis();
    let uptime_secs = ((now - state.started_at_epoch_ms).max(0) / 1000) as u64;
    Json(RelayHealthResponse {
        service: "jabaz-bot-relay".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        ok: true,
        discord_gateway_connected: guard.discord_gateway_connected,
        uptime_secs,
        configured_guild_id: (!guard.config.guild_id.is_empty()).then(|| guard.config.guild_id.clone()),
        configured_channel_id: (!guard.config.channel_id.is_empty()).then(|| guard.config.channel_id.clone()),
        timestamp_epoch_ms: now,
    })
}

async fn handle_status(
    State(state): State<RelayState>,
    headers: HeaderMap,
) -> Result<Json<RelayStatusResponse>, StatusCode> {
    if !state.verify_auth(&headers) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let guard = state.inner.read().await;
    let now = chrono::Utc::now().timestamp_millis();
    let uptime_secs = ((now - state.started_at_epoch_ms).max(0) / 1000) as u64;
    Ok(Json(RelayStatusResponse {
        monitor_state: guard.monitor_state,
        queue_status: guard.engine.current_status(),
        uptime_secs,
        last_event: guard.events.front().cloned(),
        sync_revision: guard.sync_revision,
    }))
}

#[derive(Deserialize)]
struct EventsQuery {
    since_epoch_ms: Option<i64>,
    limit: Option<usize>,
}

async fn handle_events(
    State(state): State<RelayState>,
    headers: HeaderMap,
    Query(query): Query<EventsQuery>,
) -> Result<Json<RelayEventsResponse>, StatusCode> {
    if !state.verify_auth(&headers) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let guard = state.inner.read().await;
    let since = query.since_epoch_ms.unwrap_or(0);
    let limit = query.limit.unwrap_or(50).min(200);
    let events: Vec<QueueEvent> = guard
        .events
        .iter()
        .filter(|e| e.detected_at_epoch_ms > since)
        .take(limit)
        .cloned()
        .collect();
    Ok(Json(RelayEventsResponse {
        events,
        sync_revision: guard.sync_revision,
    }))
}

async fn handle_sync(
    State(state): State<RelayState>,
    headers: HeaderMap,
    Json(incoming): Json<SyncEnvelope>,
) -> Result<Json<SyncResponse>, StatusCode> {
    if !state.verify_auth(&headers) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let mut guard = state.inner.write().await;
    let mut merged_events_count = 0usize;
    let mut merged_attempts_count = 0usize;

    for evt in incoming.events {
        if !guard
            .events
            .iter()
            .any(|e| e.idempotency_key == evt.idempotency_key)
        {
            guard.events.push_front(evt);
            merged_events_count += 1;
        }
    }
    while guard.events.len() > 500 {
        guard.events.pop_back();
    }

    for att in incoming.join_attempts {
        let should_insert = match guard.join_attempts.get(&att.idempotency_key) {
            None => true,
            Some(existing) => att.updated_at_epoch_ms > existing.updated_at_epoch_ms,
        };
        if should_insert {
            guard.join_attempts.insert(att.idempotency_key.clone(), att);
            merged_attempts_count += 1;
        }
    }

    if let Some(inc_settings) = incoming.settings {
        let accept = match &guard.latest_settings {
            None => true,
            Some(cur) => inc_settings.updated_at_epoch_ms > cur.updated_at_epoch_ms,
        };
        if accept {
            guard.latest_settings = Some(inc_settings);
        }
    }

    if merged_events_count > 0 || merged_attempts_count > 0 {
        guard.sync_revision += 1;
    }

    let envelope = SyncEnvelope {
        device_id: "jabaz-bot-relay".into(),
        platform: "relay".into(),
        revision: guard.sync_revision,
        sent_at_epoch_ms: chrono::Utc::now().timestamp_millis(),
        settings: guard.latest_settings.clone(),
        events: guard.events.iter().take(100).cloned().collect(),
        join_attempts: guard.join_attempts.values().cloned().collect(),
    };

    Ok(Json(SyncResponse {
        envelope,
        merged_events_count,
        merged_attempts_count,
    }))
}

async fn handle_ws(
    State(state): State<RelayState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<impl IntoResponse, StatusCode> {
    if !state.verify_auth(&headers) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(ws.on_upgrade(move |socket| run_ws_client(socket, state)))
}

async fn run_ws_client(socket: WebSocket, state: RelayState) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.tx.subscribe();

    let (queue_status, monitor_state) = {
        let guard = state.inner.read().await;
        (guard.engine.current_status(), guard.monitor_state)
    };
    let welcome = RelayWsServerMessage::Welcome {
        protocol_version: 1,
        server_time_epoch_ms: chrono::Utc::now().timestamp_millis(),
        queue_status,
        monitor_state,
    };
    if let Ok(json_str) = serde_json::to_string(&welcome) {
        let _ = sender.send(Message::Text(json_str.into())).await;
    }

    loop {
        tokio::select! {
            recv = rx.recv() => {
                match recv {
                    Ok(msg) => {
                        if let Ok(json_str) = serde_json::to_string(&msg) {
                            if sender.send(Message::Text(json_str.into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
            client_msg = receiver.next() => {
                match client_msg {
                    Some(Ok(Message::Text(txt))) => {
                        if let Ok(parsed) = serde_json::from_str::<RelayWsClientMessage>(&txt) {
                            match parsed {
                                RelayWsClientMessage::Ping { .. } => {
                                    let ack = RelayWsServerMessage::HeartbeatAck {
                                        server_time_epoch_ms: chrono::Utc::now().timestamp_millis(),
                                    };
                                    if let Ok(json_str) = serde_json::to_string(&ack) {
                                        let _ = sender.send(Message::Text(json_str.into())).await;
                                    }
                                }
                                RelayWsClientMessage::Subscribe { guild_id, channel_id } => {
                                    let mut guard = state.inner.write().await;
                                    if !guild_id.trim().is_empty() {
                                        guard.config.guild_id = guild_id;
                                    }
                                    if !channel_id.trim().is_empty() {
                                        guard.config.channel_id = channel_id;
                                    }
                                    let cfg = guard.config.clone();
                                    guard.engine.update_config(cfg);
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
        }
    }
}

pub fn build_http_client() -> Result<reqwest::Client, jabaz_models::ValidationError> {
    Ok(reqwest::Client::builder()
        .user_agent("JABAZ-Queue-Joiner/1.0")
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .expect("valid reqwest client"))
}

pub fn default_queue_status_unknown() -> QueueStatus {
    QueueStatus::Unknown
}
