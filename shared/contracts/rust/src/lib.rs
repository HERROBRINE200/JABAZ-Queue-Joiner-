use jabaz_models::{
    AppSettings, MonitorConnectionState, QueueEvent, QueueStatus, SyncEnvelope,
};
use serde::{Deserialize, Serialize};

pub mod endpoints {
    pub const HEALTH: &str = "/api/v1/health";
    pub const STATUS: &str = "/api/v1/status";
    pub const EVENTS: &str = "/api/v1/events";
    pub const SYNC: &str = "/api/v1/sync";
    pub const WS: &str = "/api/v1/ws";
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RelayHealthResponse {
    pub service: String,
    pub version: String,
    pub ok: bool,
    pub discord_gateway_connected: bool,
    pub uptime_secs: u64,
    pub configured_guild_id: Option<String>,
    pub configured_channel_id: Option<String>,
    pub timestamp_epoch_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RelayStatusResponse {
    pub monitor_state: MonitorConnectionState,
    pub queue_status: QueueStatus,
    pub uptime_secs: u64,
    pub last_event: Option<QueueEvent>,
    pub sync_revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RelayEventsResponse {
    pub events: Vec<QueueEvent>,
    pub sync_revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RelayWsServerMessage {
    Welcome {
        protocol_version: u16,
        server_time_epoch_ms: i64,
        queue_status: QueueStatus,
        monitor_state: MonitorConnectionState,
    },
    QueueEvent {
        event: QueueEvent,
    },
    StatusUpdate {
        monitor_state: MonitorConnectionState,
        queue_status: QueueStatus,
        uptime_secs: u64,
    },
    HeartbeatAck {
        server_time_epoch_ms: i64,
    },
    Error {
        code: String,
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RelayWsClientMessage {
    Subscribe {
        guild_id: String,
        channel_id: String,
    },
    Ping {
        client_time_epoch_ms: i64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StartOAuthRequest {
    pub client_id: String,
    pub redirect_uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SaveCredentialStatus {
    pub has_bot_token: bool,
    pub has_operator_api_token: bool,
    pub has_relay_api_key: bool,
    pub vault_backend: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SaveSettingsRequest {
    pub settings: AppSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueueParseEvaluationRequest {
    pub guild_id: String,
    pub channel_id: String,
    pub message_id: String,
    pub content: String,
    pub embed_urls: Vec<String>,
    pub component_urls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SyncResponse {
    pub envelope: SyncEnvelope,
    pub merged_events_count: usize,
    pub merged_attempts_count: usize,
}
