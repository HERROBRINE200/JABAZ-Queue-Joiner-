use futures_util::{SinkExt, StreamExt};
use jabaz_contracts::{
    endpoints, RelayHealthResponse, RelayWsClientMessage, RelayWsServerMessage, SyncResponse,
};
use jabaz_models::{
    redact_secrets, validate_destination_url, MonitorConfig, MonitorConnectionState, QueueEvent,
    QueueStatus, SyncEnvelope,
};
use jabaz_queue_monitor::compute_reconnect_backoff_ms;
use std::time::Instant;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, http::HeaderValue, Message},
};

#[derive(Debug, Clone)]
pub enum RelayClientEvent {
    StateChanged(MonitorConnectionState, String),
    QueueEventReceived(QueueEvent),
    StatusSynced(QueueStatus),
}

pub async fn probe_relay_health(
    http: &reqwest::Client,
    relay_base_url: &str,
) -> Result<(RelayHealthResponse, u64), String> {
    let base = validate_destination_url(relay_base_url, &[], false).map_err(|e| e.to_string())?;
    let url = format!("{}{}", base.as_str().trim_end_matches('/'), endpoints::HEALTH);
    let start = Instant::now();
    let resp = http
        .get(url)
        .send()
        .await
        .map_err(|e| redact_secrets(&e.to_string()))?;
    let latency = start.elapsed().as_millis() as u64;
    if !resp.status().is_success() {
        return Err(format!("Relay health HTTP {}", resp.status()));
    }
    let body: RelayHealthResponse = resp
        .json()
        .await
        .map_err(|e| redact_secrets(&e.to_string()))?;
    Ok((body, latency))
}

pub async fn sync_envelope_with_relay(
    http: &reqwest::Client,
    relay_base_url: &str,
    api_key: Option<&str>,
    envelope: &SyncEnvelope,
) -> Result<SyncResponse, String> {
    let base = validate_destination_url(relay_base_url, &[], false).map_err(|e| e.to_string())?;
    let url = format!("{}{}", base.as_str().trim_end_matches('/'), endpoints::SYNC);
    let mut req = http.post(url).json(envelope);
    if let Some(key) = api_key.filter(|k| !k.trim().is_empty()) {
        req = req.bearer_auth(key.trim());
    }
    let resp = req
        .send()
        .await
        .map_err(|e| redact_secrets(&e.to_string()))?;
    if !resp.status().is_success() {
        return Err(format!("Relay sync HTTP {}", resp.status()));
    }
    resp.json::<SyncResponse>()
        .await
        .map_err(|e| redact_secrets(&e.to_string()))
}

pub async fn run_relay_ws_stream(
    config: MonitorConfig,
    api_key: Option<String>,
    tx: mpsc::Sender<RelayClientEvent>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let valid_base = match validate_destination_url(&config.relay_base_url, &[], false) {
        Ok(u) => u,
        Err(e) => {
            let _ = tx
                .send(RelayClientEvent::StateChanged(
                    MonitorConnectionState::Error,
                    e.to_string(),
                ))
                .await;
            return;
        }
    };

    let ws_scheme = if valid_base.scheme() == "https" {
        "wss"
    } else {
        "ws"
    };
    let host = valid_base.host_str().unwrap_or("127.0.0.1");
    let port_part = valid_base
        .port()
        .map(|p| format!(":{p}"))
        .unwrap_or_default();
    let ws_url = format!("{ws_scheme}://{host}{port_part}{}", endpoints::WS);

    let mut attempt: u32 = 0;

    loop {
        if *shutdown_rx.borrow() {
            let _ = tx
                .send(RelayClientEvent::StateChanged(
                    MonitorConnectionState::Idle,
                    "Stopped".into(),
                ))
                .await;
            return;
        }

        let _ = tx
            .send(RelayClientEvent::StateChanged(
                if attempt == 0 {
                    MonitorConnectionState::Connecting
                } else {
                    MonitorConnectionState::Reconnecting
                },
                format!("Connecting to Bot Relay WebSocket (attempt {})", attempt + 1),
            ))
            .await;

        let Ok(mut req) = ws_url.clone().into_client_request() else {
            return;
        };
        if let Some(key) = api_key.as_deref().filter(|k| !k.trim().is_empty()) {
            if let Ok(val) = HeaderValue::from_str(&format!("Bearer {}", key.trim())) {
                req.headers_mut().insert("Authorization", val);
            }
        }

        match connect_async(req).await {
            Ok((ws_stream, _)) => {
                attempt = 0;
                let (mut write, mut read) = ws_stream.split();
                let sub = RelayWsClientMessage::Subscribe {
                    guild_id: config.guild_id.clone(),
                    channel_id: config.channel_id.clone(),
                };
                if let Ok(sub_json) = serde_json::to_string(&sub) {
                    let _ = write.send(Message::Text(sub_json.into())).await;
                }
                let _ = tx
                    .send(RelayClientEvent::StateChanged(
                        MonitorConnectionState::Active,
                        "Connected to JABAZ Bot Relay".into(),
                    ))
                    .await;

                let mut ping_interval =
                    tokio::time::interval(std::time::Duration::from_secs(20));

                loop {
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                let _ = write.send(Message::Close(None)).await;
                                let _ = tx.send(RelayClientEvent::StateChanged(MonitorConnectionState::Idle, "Stopped".into())).await;
                                return;
                            }
                        }
                        _ = ping_interval.tick() => {
                            let ping = RelayWsClientMessage::Ping {
                                client_time_epoch_ms: chrono::Utc::now().timestamp_millis(),
                            };
                            if let Ok(p) = serde_json::to_string(&ping) {
                                if write.send(Message::Text(p.into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                        frame_opt = read.next() => {
                            let Some(Ok(frame)) = frame_opt else {
                                break;
                            };
                            if let Message::Text(txt) = frame {
                                if let Ok(msg) = serde_json::from_str::<RelayWsServerMessage>(&txt) {
                                    match msg {
                                        RelayWsServerMessage::Welcome { queue_status, .. } => {
                                            let _ = tx.send(RelayClientEvent::StatusSynced(queue_status)).await;
                                        }
                                        RelayWsServerMessage::QueueEvent { event } => {
                                            let _ = tx.send(RelayClientEvent::QueueEventReceived(event)).await;
                                        }
                                        RelayWsServerMessage::StatusUpdate { queue_status, .. } => {
                                            let _ = tx.send(RelayClientEvent::StatusSynced(queue_status)).await;
                                        }
                                        RelayWsServerMessage::Error { message, .. } => {
                                            let _ = tx.send(RelayClientEvent::StateChanged(MonitorConnectionState::Error, message)).await;
                                        }
                                        RelayWsServerMessage::HeartbeatAck { .. } => {}
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Err(e) => {
                let _ = tx
                    .send(RelayClientEvent::StateChanged(
                        MonitorConnectionState::Reconnecting,
                        format!("Relay connection failed: {}", redact_secrets(&e.to_string())),
                    ))
                    .await;
            }
        }

        attempt = attempt.saturating_add(1);
        let delay = compute_reconnect_backoff_ms(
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
            _ = tokio::time::sleep(std::time::Duration::from_millis(delay)) => {}
        }
    }
}
