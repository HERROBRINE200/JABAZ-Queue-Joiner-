use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use thiserror::Error;
use url::Url;

pub const MIN_CPS_TARGET: u32 = 1;
pub const MAX_CPS_TARGET: u32 = 1000;
pub const MIN_WORKMANAGER_POLL_MINUTES: u32 = 15;
pub const DEFAULT_DESKTOP_REDIRECT_URI: &str = "http://127.0.0.1:49215/oauth/callback";
pub const DEFAULT_ANDROID_REDIRECT_URI: &str = "jabaz://oauth/callback";

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ValidationError {
    #[error("Invalid Discord snowflake ID: must be 17 to 20 numeric digits")]
    InvalidSnowflake,
    #[error("Invalid destination URL: {0}")]
    InvalidUrl(String),
    #[error("Destination URL host '{0}' is not in the configured domain allowlist")]
    DomainNotAllowed(String),
    #[error("Invalid OAuth2 redirect URI: {0}")]
    InvalidRedirectUri(String),
    #[error("CPS target {0} is out of valid bounds ({MIN_CPS_TARGET}..={MAX_CPS_TARGET})")]
    InvalidCpsTarget(u32),
    #[error("Polling interval must be at least {MIN_WORKMANAGER_POLL_MINUTES} minutes")]
    InvalidPollInterval,
    #[error("Cooldown seconds must be between 1 and 3600")]
    InvalidCooldown,
    #[error("User account tokens and passwords are never accepted; use OAuth2 PKCE or an authorized Bot token")]
    ProhibitedCredentialType,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AuthConnectionState {
    Disconnected,
    Authenticating,
    Connected,
    ExpiringSoon,
    Expired,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiscordUserProfile {
    pub id: String,
    pub username: String,
    pub global_name: Option<String>,
    pub avatar: Option<String>,
    pub avatar_url: String,
}

impl DiscordUserProfile {
    pub fn compute_avatar_url(user_id: &str, avatar_hash: Option<&str>) -> String {
        if let Some(hash) = avatar_hash.filter(|h| !h.is_empty()) {
            let ext = if hash.starts_with("a_") { "gif" } else { "png" };
            format!("https://cdn.discordapp.com/avatars/{user_id}/{hash}.{ext}?size=256")
        } else {
            let numeric_id: u64 = user_id.parse().unwrap_or(0);
            let index = (numeric_id >> 22) % 6;
            format!("https://cdn.discordapp.com/embed/avatars/{index}.png")
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthSessionSummary {
    pub state: AuthConnectionState,
    pub user: Option<DiscordUserProfile>,
    pub scopes: Vec<String>,
    pub expires_at_epoch_ms: Option<i64>,
    pub connected_at_epoch_ms: Option<i64>,
    pub has_refresh_token: bool,
    pub client_id: String,
    pub redirect_uri: String,
    pub last_error: Option<String>,
}

impl Default for AuthSessionSummary {
    fn default() -> Self {
        Self {
            state: AuthConnectionState::Disconnected,
            user: None,
            scopes: vec!["identify".to_string()],
            expires_at_epoch_ms: None,
            connected_at_epoch_ms: None,
            has_refresh_token: false,
            client_id: String::new(),
            redirect_uri: DEFAULT_DESKTOP_REDIRECT_URI.to_string(),
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QueueStatus {
    Unknown,
    Open,
    Closing,
    Closed,
    Paused,
    Full,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MonitorConnectionState {
    Idle,
    Connecting,
    Active,
    Reconnecting,
    Paused,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MonitorSourceMode {
    BotRelay,
    DirectBotGateway,
    OperatorWebhook,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QueueDestinationKind {
    OfficialUrl,
    DiscordInteraction,
    OperatorApi,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QueueEvent {
    pub event_id: String,
    pub idempotency_key: String,
    pub guild_id: String,
    pub channel_id: String,
    pub message_id: String,
    pub author_id: Option<String>,
    pub author_name: Option<String>,
    pub status: QueueStatus,
    pub title: String,
    pub raw_excerpt: String,
    pub destination_kind: QueueDestinationKind,
    pub destination_url: Option<String>,
    pub confidence_score: f64,
    pub source_mode: MonitorSourceMode,
    pub detected_at_epoch_ms: i64,
    pub source_timestamp_epoch_ms: i64,
    pub duplicate_suppressed_count: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JoinStatus {
    Idle,
    Pending,
    OpenedDestination,
    ApiSubmitted,
    Joined,
    Failed,
    BlockedByPolicy,
    CooldownSkipped,
    DuplicatePrevented,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JoinAttempt {
    pub attempt_id: String,
    pub event_id: String,
    pub idempotency_key: String,
    pub status: JoinStatus,
    pub destination_url: Option<String>,
    pub action_taken: String,
    pub message: String,
    pub latency_ms: Option<u64>,
    pub http_status: Option<u16>,
    pub created_at_epoch_ms: i64,
    pub updated_at_epoch_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MonitorConfig {
    pub source_mode: MonitorSourceMode,
    pub relay_base_url: String,
    pub guild_id: String,
    pub channel_id: String,
    pub open_keywords: Vec<String>,
    pub close_keywords: Vec<String>,
    pub paused_keywords: Vec<String>,
    pub full_keywords: Vec<String>,
    pub require_official_url: bool,
    pub allowed_domains: Vec<String>,
    pub reconnect_base_delay_ms: u64,
    pub reconnect_max_delay_ms: u64,
    pub dedup_window_secs: u64,
}

impl Default for MonitorConfig {
    fn default() -> Self {
        Self {
            source_mode: MonitorSourceMode::BotRelay,
            relay_base_url: String::new(),
            guild_id: String::new(),
            channel_id: String::new(),
            open_keywords: vec![
                "queue open".into(),
                "queue is open".into(),
                "queue is now open".into(),
                "queue now open".into(),
                "queue opened".into(),
                "queue has opened".into(),
                "join now".into(),
                "entries open".into(),
                "registration open".into(),
            ],
            close_keywords: vec![
                "queue closed".into(),
                "queue is closed".into(),
                "entries closed".into(),
                "queue ended".into(),
            ],
            paused_keywords: vec!["queue paused".into(), "on hold".into()],
            full_keywords: vec!["queue full".into(), "capacity reached".into()],
            require_official_url: true,
            allowed_domains: vec![],
            reconnect_base_delay_ms: 1000,
            reconnect_max_delay_ms: 30000,
            dedup_window_secs: 300,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutoJoinSettings {
    pub enabled: bool,
    pub auto_open_url: bool,
    pub use_operator_api: bool,
    pub operator_api_url: Option<String>,
    pub cooldown_seconds: u32,
    pub prevent_duplicates: bool,
    pub require_domain_allowlist: bool,
    pub respect_rate_limits: bool,
}

impl Default for AutoJoinSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_open_url: true,
            use_operator_api: false,
            operator_api_url: None,
            cooldown_seconds: 15,
            prevent_duplicates: true,
            require_domain_allowlist: false,
            respect_rate_limits: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NotificationSettings {
    pub enabled: bool,
    pub notify_on_queue_open: bool,
    pub notify_on_queue_close: bool,
    pub notify_on_join_result: bool,
    pub notify_on_connection_drop: bool,
    pub sound_enabled: bool,
    pub high_priority_alerts: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            notify_on_queue_open: true,
            notify_on_queue_close: false,
            notify_on_join_result: true,
            notify_on_connection_drop: true,
            sound_enabled: true,
            high_priority_alerts: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppSettings {
    pub discord_client_id: String,
    pub oauth_redirect_uri: String,
    pub monitor: MonitorConfig,
    pub auto_join: AutoJoinSettings,
    pub notifications: NotificationSettings,
    pub minimize_to_tray: bool,
    pub start_with_windows: bool,
    pub foreground_service_enabled: bool,
    pub battery_saver_polling_minutes: u32,
    pub cps_target: u32,
    pub sync_enabled: bool,
    pub updated_at_epoch_ms: i64,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            discord_client_id: String::new(),
            oauth_redirect_uri: DEFAULT_DESKTOP_REDIRECT_URI.to_string(),
            monitor: MonitorConfig::default(),
            auto_join: AutoJoinSettings::default(),
            notifications: NotificationSettings::default(),
            minimize_to_tray: true,
            start_with_windows: false,
            foreground_service_enabled: false,
            battery_saver_polling_minutes: MIN_WORKMANAGER_POLL_MINUTES,
            cps_target: 20,
            sync_enabled: false,
            updated_at_epoch_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CpsBenchmarkMode {
    ManualInput,
    SyntheticTimer,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CpsBenchmarkConfig {
    pub target_cps: u32,
    pub duration_secs: u32,
    pub mode: CpsBenchmarkMode,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CpsBenchmarkStats {
    pub mode: CpsBenchmarkMode,
    pub target_cps: u32,
    pub elapsed_ms: u64,
    pub total_events: u64,
    pub current_cps: f64,
    pub average_cps: f64,
    pub peak_cps: f64,
    pub mean_interval_ms: f64,
    pub p95_jitter_ms: f64,
    pub stability_percent: f64,
    pub running: bool,
    pub samples_cps: Vec<f64>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActivityCategory {
    Auth,
    Monitor,
    Queue,
    Join,
    Diagnostics,
    Settings,
    Security,
    Sync,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActivitySeverity {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActivityLogEntry {
    pub id: String,
    pub category: ActivityCategory,
    pub severity: ActivitySeverity,
    pub title: String,
    pub detail: String,
    pub timestamp_epoch_ms: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticStatus {
    Pass,
    Warn,
    Fail,
    Unconfigured,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiagnosticCheck {
    pub id: String,
    pub name: String,
    pub status: DiagnosticStatus,
    pub latency_ms: Option<u64>,
    pub summary: String,
    pub remediation: Option<String>,
    pub checked_at_epoch_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DashboardSnapshot {
    pub auth: AuthSessionSummary,
    pub monitor_state: MonitorConnectionState,
    pub monitoring_uptime_secs: u64,
    pub queue_status: QueueStatus,
    pub last_queue_event: Option<QueueEvent>,
    pub last_join_attempt: Option<JoinAttempt>,
    pub auto_join: AutoJoinSettings,
    pub recent_activity: Vec<ActivityLogEntry>,
    pub sync_revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SyncEnvelope {
    pub device_id: String,
    pub platform: String,
    pub revision: u64,
    pub sent_at_epoch_ms: i64,
    pub settings: Option<AppSettings>,
    pub events: Vec<QueueEvent>,
    pub join_attempts: Vec<JoinAttempt>,
}

pub fn validate_snowflake(id: &str) -> Result<(), ValidationError> {
    static SNOWFLAKE_RE: OnceLock<Regex> = OnceLock::new();
    let re = SNOWFLAKE_RE.get_or_init(|| Regex::new(r"^[0-9]{17,20}$").expect("valid regex"));
    if re.is_match(id.trim()) {
        Ok(())
    } else {
        Err(ValidationError::InvalidSnowflake)
    }
}

pub fn validate_cps_target(target: u32) -> Result<u32, ValidationError> {
    if (MIN_CPS_TARGET..=MAX_CPS_TARGET).contains(&target) {
        Ok(target)
    } else {
        Err(ValidationError::InvalidCpsTarget(target))
    }
}

pub fn validate_redirect_uri(uri: &str) -> Result<Url, ValidationError> {
    let parsed = Url::parse(uri.trim())
        .map_err(|e| ValidationError::InvalidRedirectUri(e.to_string()))?;
    let scheme = parsed.scheme();
    if scheme == "jabaz" {
        if parsed.host_str() == Some("oauth") && parsed.path() == "/callback" {
            return Ok(parsed);
        }
        return Err(ValidationError::InvalidRedirectUri(
            "Custom scheme redirect must be jabaz://oauth/callback".into(),
        ));
    }
    if scheme == "http" {
        let host = parsed.host_str().unwrap_or_default();
        if (host == "127.0.0.1" || host == "localhost")
            && parsed.port().is_some()
            && parsed.path() == "/oauth/callback"
        {
            return Ok(parsed);
        }
        return Err(ValidationError::InvalidRedirectUri(
            "Loopback redirect must target 127.0.0.1 or localhost with explicit port and /oauth/callback".into(),
        ));
    }
    Err(ValidationError::InvalidRedirectUri(
        "Redirect URI must use loopback http://127.0.0.1:<port>/oauth/callback or jabaz://oauth/callback".into(),
    ))
}

pub fn validate_destination_url(
    raw: &str,
    allowed_domains: &[String],
    require_allowlist: bool,
) -> Result<Url, ValidationError> {
    let parsed =
        Url::parse(raw.trim()).map_err(|e| ValidationError::InvalidUrl(e.to_string()))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ValidationError::InvalidUrl(
            "Embedded URL credentials are not permitted".into(),
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| ValidationError::InvalidUrl("Missing URL host".into()))?
        .to_ascii_lowercase();

    let is_local_test = parsed.scheme() == "http" && (host == "127.0.0.1" || host == "localhost");
    if parsed.scheme() != "https" && !is_local_test {
        return Err(ValidationError::InvalidUrl(
            "Only HTTPS official destination URLs are permitted".into(),
        ));
    }

    if !allowed_domains.is_empty() || require_allowlist {
        let permitted = allowed_domains.iter().any(|d| {
            let dom = d.trim().to_ascii_lowercase();
            !dom.is_empty() && (host == dom || host.ends_with(&format!(".{dom}")))
        });
        if !permitted {
            return Err(ValidationError::DomainNotAllowed(host));
        }
    }

    Ok(parsed)
}

pub fn validate_settings(settings: &AppSettings) -> Result<(), ValidationError> {
    if !settings.discord_client_id.trim().is_empty() {
        validate_snowflake(&settings.discord_client_id)?;
    }
    validate_redirect_uri(&settings.oauth_redirect_uri)?;
    validate_cps_target(settings.cps_target)?;
    if settings.battery_saver_polling_minutes < MIN_WORKMANAGER_POLL_MINUTES {
        return Err(ValidationError::InvalidPollInterval);
    }
    if !(1..=3600).contains(&settings.auto_join.cooldown_seconds) {
        return Err(ValidationError::InvalidCooldown);
    }
    if !settings.monitor.guild_id.trim().is_empty() {
        validate_snowflake(&settings.monitor.guild_id)?;
    }
    if !settings.monitor.channel_id.trim().is_empty() {
        validate_snowflake(&settings.monitor.channel_id)?;
    }
    if !settings.monitor.relay_base_url.trim().is_empty() {
        validate_destination_url(&settings.monitor.relay_base_url, &[], false)?;
    }
    if let Some(op_url) = settings
        .auto_join
        .operator_api_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        validate_destination_url(op_url, &[], false)?;
    }
    Ok(())
}

/// Redacts Bearer tokens, Bot tokens, OAuth2 query parameters, and JSON credential fields before logging.
pub fn redact_secrets(input: &str) -> String {
    static BEARER_RE: OnceLock<Regex> = OnceLock::new();
    static QUERY_RE: OnceLock<Regex> = OnceLock::new();
    static JSON_SECRET_RE: OnceLock<Regex> = OnceLock::new();
    static DISCORD_TOKEN_RE: OnceLock<Regex> = OnceLock::new();

    let bearer = BEARER_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(Bearer|Bot)\s+[A-Za-z0-9._\-]{8,}").expect("valid bearer regex")
    });
    let query = QUERY_RE.get_or_init(|| {
        Regex::new(r"(?i)(access_token|refresh_token|code|code_verifier|client_secret|token)=([^&\s]+)")
            .expect("valid query regex")
    });
    let json_secret = JSON_SECRET_RE.get_or_init(|| {
        Regex::new(r#"(?i)("(?:access_token|refresh_token|bot_token|client_secret|code_verifier|authorization|api_key)"\s*:\s*")([^"]+)(")"#)
            .expect("valid json secret regex")
    });
    let discord_tok = DISCORD_TOKEN_RE.get_or_init(|| {
        Regex::new(r"\b[A-Za-z0-9_\-]{20,}\.[A-Za-z0-9_\-]{5,}\.[A-Za-z0-9_\-]{20,}\b")
            .expect("valid token shape regex")
    });

    let step1 = bearer.replace_all(input, "$1 [REDACTED]");
    let step2 = query.replace_all(&step1, "$1=[REDACTED]");
    let step3 = json_secret.replace_all(&step2, "$1[REDACTED]$3");
    discord_tok.replace_all(&step3, "[REDACTED_TOKEN]").into_owned()
}
