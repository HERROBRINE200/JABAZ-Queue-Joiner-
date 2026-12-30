import type {
  AppSettings,
  MonitorConnectionState,
  QueueEvent,
  QueueStatus,
  SyncEnvelope,
} from "../../models/ts";

export const RELAY_ENDPOINTS = {
  HEALTH: "/api/v1/health",
  STATUS: "/api/v1/status",
  EVENTS: "/api/v1/events",
  SYNC: "/api/v1/sync",
  WS: "/api/v1/ws",
} as const;

export const TAURI_COMMANDS = {
  GET_DASHBOARD_SNAPSHOT: "get_dashboard_snapshot",
  GET_SETTINGS: "get_settings",
  SAVE_SETTINGS: "save_settings",
  GET_CREDENTIAL_STATUS: "get_credential_status",
  SAVE_BOT_TOKEN: "save_bot_token",
  SAVE_OPERATOR_TOKEN: "save_operator_token",
  SAVE_RELAY_API_KEY: "save_relay_api_key",
  CLEAR_STORED_SECRETS: "clear_stored_secrets",
  START_DISCORD_OAUTH: "start_discord_oauth",
  REFRESH_DISCORD_SESSION: "refresh_discord_session",
  LOGOUT_DISCORD: "logout_discord",
  START_MONITORING: "start_monitoring",
  STOP_MONITORING: "stop_monitoring",
  GET_QUEUE_HISTORY: "get_queue_history",
  GET_JOIN_HISTORY: "get_join_history",
  TRIGGER_MANUAL_JOIN: "trigger_manual_join",
  EVALUATE_ANNOUNCEMENT_DRY_RUN: "evaluate_announcement_dry_run",
  START_CPS_BENCHMARK: "start_cps_benchmark",
  RECORD_CPS_MANUAL_CLICK: "record_cps_manual_click",
  STOP_CPS_BENCHMARK: "stop_cps_benchmark",
  GET_CPS_BENCHMARK_STATS: "get_cps_benchmark_stats",
  GET_ACTIVITY_LOGS: "get_activity_logs",
  CLEAR_ACTIVITY_LOGS: "clear_activity_logs",
  RUN_DIAGNOSTICS: "run_diagnostics",
  SYNC_WITH_RELAY: "sync_with_relay",
  SEND_TEST_NOTIFICATION: "send_test_notification",
} as const;

export interface RelayHealthResponse {
  service: string;
  version: string;
  ok: boolean;
  discord_gateway_connected: boolean;
  uptime_secs: number;
  configured_guild_id: string | null;
  configured_channel_id: string | null;
  timestamp_epoch_ms: number;
}

export interface RelayStatusResponse {
  monitor_state: MonitorConnectionState;
  queue_status: QueueStatus;
  uptime_secs: number;
  last_event: QueueEvent | null;
  sync_revision: number;
}

export interface RelayEventsResponse {
  events: QueueEvent[];
  sync_revision: number;
}

export type RelayWsServerMessage =
  | {
      type: "welcome";
      protocol_version: number;
      server_time_epoch_ms: number;
      queue_status: QueueStatus;
      monitor_state: MonitorConnectionState;
    }
  | {
      type: "queue_event";
      event: QueueEvent;
    }
  | {
      type: "status_update";
      monitor_state: MonitorConnectionState;
      queue_status: QueueStatus;
      uptime_secs: number;
    }
  | {
      type: "heartbeat_ack";
      server_time_epoch_ms: number;
    }
  | {
      type: "error";
      code: string;
      message: string;
    };

export interface SaveCredentialStatus {
  has_bot_token: boolean;
  has_operator_api_token: boolean;
  has_relay_api_key: boolean;
  vault_backend: string;
}

export interface QueueParseEvaluationRequest {
  guild_id: string;
  channel_id: string;
  message_id: string;
  content: string;
  embed_urls: string[];
  component_urls: string[];
}

export interface SyncResponse {
  envelope: SyncEnvelope;
  merged_events_count: number;
  merged_attempts_count: number;
}

export interface SaveSettingsRequest {
  settings: AppSettings;
}
