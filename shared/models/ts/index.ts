export type AuthConnectionState =
  | "disconnected"
  | "authenticating"
  | "connected"
  | "expiring_soon"
  | "expired"
  | "error";

export interface DiscordUserProfile {
  id: string;
  username: string;
  global_name: string | null;
  avatar: string | null;
  avatar_url: string;
}

export interface AuthSessionSummary {
  state: AuthConnectionState;
  user: DiscordUserProfile | null;
  scopes: string[];
  expires_at_epoch_ms: number | null;
  connected_at_epoch_ms: number | null;
  has_refresh_token: boolean;
  client_id: string;
  redirect_uri: string;
  last_error: string | null;
}

export type QueueStatus =
  | "unknown"
  | "open"
  | "closing"
  | "closed"
  | "paused"
  | "full";

export type MonitorConnectionState =
  | "idle"
  | "connecting"
  | "active"
  | "reconnecting"
  | "paused"
  | "error";

export type MonitorSourceMode =
  | "bot_relay"
  | "direct_bot_gateway"
  | "operator_webhook";

export type QueueDestinationKind =
  | "official_url"
  | "discord_interaction"
  | "operator_api"
  | "none";

export interface QueueEvent {
  event_id: string;
  idempotency_key: string;
  guild_id: string;
  channel_id: string;
  message_id: string;
  author_id: string | null;
  author_name: string | null;
  status: QueueStatus;
  title: string;
  raw_excerpt: string;
  destination_kind: QueueDestinationKind;
  destination_url: string | null;
  confidence_score: number;
  source_mode: MonitorSourceMode;
  detected_at_epoch_ms: number;
  source_timestamp_epoch_ms: number;
  duplicate_suppressed_count: number;
}

export type JoinStatus =
  | "idle"
  | "pending"
  | "opened_destination"
  | "api_submitted"
  | "joined"
  | "failed"
  | "blocked_by_policy"
  | "cooldown_skipped"
  | "duplicate_prevented";

export interface JoinAttempt {
  attempt_id: string;
  event_id: string;
  idempotency_key: string;
  status: JoinStatus;
  destination_url: string | null;
  action_taken: string;
  message: string;
  latency_ms: number | null;
  http_status: number | null;
  created_at_epoch_ms: number;
  updated_at_epoch_ms: number;
}

export interface MonitorConfig {
  source_mode: MonitorSourceMode;
  relay_base_url: string;
  guild_id: string;
  channel_id: string;
  open_keywords: string[];
  close_keywords: string[];
  paused_keywords: string[];
  full_keywords: string[];
  require_official_url: boolean;
  allowed_domains: string[];
  reconnect_base_delay_ms: number;
  reconnect_max_delay_ms: number;
  dedup_window_secs: number;
}

export interface AutoJoinSettings {
  enabled: boolean;
  auto_open_url: boolean;
  use_operator_api: boolean;
  operator_api_url: string | null;
  cooldown_seconds: number;
  prevent_duplicates: boolean;
  require_domain_allowlist: boolean;
  respect_rate_limits: boolean;
}

export interface NotificationSettings {
  enabled: boolean;
  notify_on_queue_open: boolean;
  notify_on_queue_close: boolean;
  notify_on_join_result: boolean;
  notify_on_connection_drop: boolean;
  sound_enabled: boolean;
  high_priority_alerts: boolean;
}

export interface AppSettings {
  discord_client_id: string;
  oauth_redirect_uri: string;
  monitor: MonitorConfig;
  auto_join: AutoJoinSettings;
  notifications: NotificationSettings;
  minimize_to_tray: boolean;
  start_with_windows: boolean;
  foreground_service_enabled: boolean;
  battery_saver_polling_minutes: number;
  cps_target: number;
  sync_enabled: boolean;
  updated_at_epoch_ms: number;
}

export type CpsBenchmarkMode = "manual_input" | "synthetic_timer";

export interface CpsBenchmarkConfig {
  target_cps: number;
  duration_secs: number;
  mode: CpsBenchmarkMode;
}

export interface CpsBenchmarkStats {
  mode: CpsBenchmarkMode;
  target_cps: number;
  elapsed_ms: number;
  total_events: number;
  current_cps: number;
  average_cps: number;
  peak_cps: number;
  mean_interval_ms: number;
  p95_jitter_ms: number;
  stability_percent: number;
  running: boolean;
  samples_cps: number[];
}

export type ActivityCategory =
  | "auth"
  | "monitor"
  | "queue"
  | "join"
  | "diagnostics"
  | "settings"
  | "security"
  | "sync";

export type ActivitySeverity = "info" | "success" | "warning" | "error";

export interface ActivityLogEntry {
  id: string;
  category: ActivityCategory;
  severity: ActivitySeverity;
  title: string;
  detail: string;
  timestamp_epoch_ms: number;
}

export type DiagnosticStatus = "pass" | "warn" | "fail" | "unconfigured";

export interface DiagnosticCheck {
  id: string;
  name: string;
  status: DiagnosticStatus;
  latency_ms: number | null;
  summary: string;
  remediation: string | null;
  checked_at_epoch_ms: number;
}

export interface DashboardSnapshot {
  auth: AuthSessionSummary;
  monitor_state: MonitorConnectionState;
  monitoring_uptime_secs: number;
  queue_status: QueueStatus;
  last_queue_event: QueueEvent | null;
  last_join_attempt: JoinAttempt | null;
  auto_join: AutoJoinSettings;
  recent_activity: ActivityLogEntry[];
  sync_revision: number;
}

export interface SyncEnvelope {
  device_id: string;
  platform: "windows" | "android" | "relay";
  revision: number;
  sent_at_epoch_ms: number;
  settings: AppSettings | null;
  events: QueueEvent[];
  join_attempts: JoinAttempt[];
}

export const MIN_CPS_TARGET = 1;
export const MAX_CPS_TARGET = 1000;
