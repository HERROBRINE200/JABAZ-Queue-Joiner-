import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { TAURI_COMMANDS } from "@shared-contracts";
import type {
  QueueParseEvaluationRequest,
  SaveCredentialStatus,
  SyncResponse,
} from "@shared-contracts";
import type {
  ActivityLogEntry,
  AppSettings,
  AuthSessionSummary,
  CpsBenchmarkConfig,
  CpsBenchmarkStats,
  DashboardSnapshot,
  DiagnosticCheck,
  JoinAttempt,
  QueueEvent,
} from "@shared-models";

export const STATE_UPDATED_EVENT = "jabaz://state-updated";
export const CPS_UPDATED_EVENT = "jabaz://cps-updated";

export const desktopApi = {
  getDashboardSnapshot: () =>
    invoke<DashboardSnapshot>(TAURI_COMMANDS.GET_DASHBOARD_SNAPSHOT),

  getSettings: () => invoke<AppSettings>(TAURI_COMMANDS.GET_SETTINGS),

  saveSettings: (settings: AppSettings) =>
    invoke<AppSettings>(TAURI_COMMANDS.SAVE_SETTINGS, { settings }),

  getCredentialStatus: () =>
    invoke<SaveCredentialStatus>(TAURI_COMMANDS.GET_CREDENTIAL_STATUS),

  saveBotToken: (token: string) =>
    invoke<SaveCredentialStatus>(TAURI_COMMANDS.SAVE_BOT_TOKEN, { token }),

  saveOperatorToken: (token: string) =>
    invoke<SaveCredentialStatus>(TAURI_COMMANDS.SAVE_OPERATOR_TOKEN, { token }),

  saveRelayApiKey: (apiKey: string) =>
    invoke<SaveCredentialStatus>(TAURI_COMMANDS.SAVE_RELAY_API_KEY, { apiKey }),

  clearStoredSecrets: () => invoke<void>(TAURI_COMMANDS.CLEAR_STORED_SECRETS),

  startDiscordOAuth: (clientId: string, redirectUri: string) =>
    invoke<AuthSessionSummary>(TAURI_COMMANDS.START_DISCORD_OAUTH, {
      request: { client_id: clientId, redirect_uri: redirectUri },
    }),

  refreshDiscordSession: () =>
    invoke<AuthSessionSummary>(TAURI_COMMANDS.REFRESH_DISCORD_SESSION),

  logoutDiscord: () =>
    invoke<AuthSessionSummary>(TAURI_COMMANDS.LOGOUT_DISCORD),

  startMonitoring: () => invoke<void>(TAURI_COMMANDS.START_MONITORING),

  stopMonitoring: () => invoke<void>(TAURI_COMMANDS.STOP_MONITORING),

  getQueueHistory: () => invoke<QueueEvent[]>(TAURI_COMMANDS.GET_QUEUE_HISTORY),

  getJoinHistory: () => invoke<JoinAttempt[]>(TAURI_COMMANDS.GET_JOIN_HISTORY),

  triggerManualJoin: (eventId: string) =>
    invoke<JoinAttempt>(TAURI_COMMANDS.TRIGGER_MANUAL_JOIN, { eventId }),

  evaluateAnnouncementDryRun: (request: QueueParseEvaluationRequest) =>
    invoke<string>(TAURI_COMMANDS.EVALUATE_ANNOUNCEMENT_DRY_RUN, { request }),

  startCpsBenchmark: (config: CpsBenchmarkConfig) =>
    invoke<CpsBenchmarkStats>(TAURI_COMMANDS.START_CPS_BENCHMARK, { config }),

  recordCpsManualClick: () =>
    invoke<CpsBenchmarkStats>(TAURI_COMMANDS.RECORD_CPS_MANUAL_CLICK),

  stopCpsBenchmark: () =>
    invoke<CpsBenchmarkStats>(TAURI_COMMANDS.STOP_CPS_BENCHMARK),

  getCpsBenchmarkStats: () =>
    invoke<CpsBenchmarkStats>(TAURI_COMMANDS.GET_CPS_BENCHMARK_STATS),

  getActivityLogs: () =>
    invoke<ActivityLogEntry[]>(TAURI_COMMANDS.GET_ACTIVITY_LOGS),

  clearActivityLogs: () => invoke<void>(TAURI_COMMANDS.CLEAR_ACTIVITY_LOGS),

  runDiagnostics: () =>
    invoke<DiagnosticCheck[]>(TAURI_COMMANDS.RUN_DIAGNOSTICS),

  syncWithRelay: () => invoke<SyncResponse>(TAURI_COMMANDS.SYNC_WITH_RELAY),

  sendTestNotification: () =>
    invoke<void>(TAURI_COMMANDS.SEND_TEST_NOTIFICATION),

  onStateUpdated: (cb: () => void) => listen(STATE_UPDATED_EVENT, cb),

  onCpsUpdated: (cb: (stats: CpsBenchmarkStats) => void) =>
    listen<CpsBenchmarkStats>(CPS_UPDATED_EVENT, (ev) => cb(ev.payload)),
};
