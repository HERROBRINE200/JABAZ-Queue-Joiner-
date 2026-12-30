package com.jabaz.queuejoiner.shared.models

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

object JabazConstants {
    const val MIN_CPS_TARGET = 1
    const val MAX_CPS_TARGET = 1000
    const val MIN_WORKMANAGER_POLL_MINUTES = 15
    const val DEFAULT_ANDROID_REDIRECT_URI = "jabaz://oauth/callback"
}

@Serializable
enum class AuthConnectionState {
    @SerialName("disconnected") DISCONNECTED,
    @SerialName("authenticating") AUTHENTICATING,
    @SerialName("connected") CONNECTED,
    @SerialName("expiring_soon") EXPIRING_SOON,
    @SerialName("expired") EXPIRED,
    @SerialName("error") ERROR
}

@Serializable
data class DiscordUserProfile(
    val id: String,
    val username: String,
    @SerialName("global_name") val globalName: String? = null,
    val avatar: String? = null,
    @SerialName("avatar_url") val avatarUrl: String
) {
    companion object {
        fun computeAvatarUrl(userId: String, avatarHash: String?): String {
            return if (!avatarHash.isNullOrBlank()) {
                val ext = if (avatarHash.startsWith("a_")) "gif" else "png"
                "https://cdn.discordapp.com/avatars/$userId/$avatarHash.$ext?size=256"
            } else {
                val num = userId.toLongOrNull() ?: 0L
                val idx = ((num ushr 22) % 6L).toInt()
                "https://cdn.discordapp.com/embed/avatars/$idx.png"
            }
        }
    }
}

@Serializable
data class AuthSessionSummary(
    val state: AuthConnectionState = AuthConnectionState.DISCONNECTED,
    val user: DiscordUserProfile? = null,
    val scopes: List<String> = listOf("identify"),
    @SerialName("expires_at_epoch_ms") val expiresAtEpochMs: Long? = null,
    @SerialName("connected_at_epoch_ms") val connectedAtEpochMs: Long? = null,
    @SerialName("has_refresh_token") val hasRefreshToken: Boolean = false,
    @SerialName("client_id") val clientId: String = "",
    @SerialName("redirect_uri") val redirectUri: String = JabazConstants.DEFAULT_ANDROID_REDIRECT_URI,
    @SerialName("last_error") val lastError: String? = null
)

@Serializable
enum class QueueStatus {
    @SerialName("unknown") UNKNOWN,
    @SerialName("open") OPEN,
    @SerialName("closing") CLOSING,
    @SerialName("closed") CLOSED,
    @SerialName("paused") PAUSED,
    @SerialName("full") FULL
}

@Serializable
enum class MonitorConnectionState {
    @SerialName("idle") IDLE,
    @SerialName("connecting") CONNECTING,
    @SerialName("active") ACTIVE,
    @SerialName("reconnecting") RECONNECTING,
    @SerialName("paused") PAUSED,
    @SerialName("error") ERROR
}

@Serializable
enum class MonitorSourceMode {
    @SerialName("bot_relay") BOT_RELAY,
    @SerialName("direct_bot_gateway") DIRECT_BOT_GATEWAY,
    @SerialName("operator_webhook") OPERATOR_WEBHOOK
}

@Serializable
enum class QueueDestinationKind {
    @SerialName("official_url") OFFICIAL_URL,
    @SerialName("discord_interaction") DISCORD_INTERACTION,
    @SerialName("operator_api") OPERATOR_API,
    @SerialName("none") NONE
}

@Serializable
data class QueueEvent(
    @SerialName("event_id") val eventId: String,
    @SerialName("idempotency_key") val idempotencyKey: String,
    @SerialName("guild_id") val guildId: String,
    @SerialName("channel_id") val channelId: String,
    @SerialName("message_id") val messageId: String,
    @SerialName("author_id") val authorId: String? = null,
    @SerialName("author_name") val authorName: String? = null,
    val status: QueueStatus,
    val title: String,
    @SerialName("raw_excerpt") val rawExcerpt: String,
    @SerialName("destination_kind") val destinationKind: QueueDestinationKind,
    @SerialName("destination_url") val destinationUrl: String? = null,
    @SerialName("confidence_score") val confidenceScore: Double,
    @SerialName("source_mode") val sourceMode: MonitorSourceMode,
    @SerialName("detected_at_epoch_ms") val detectedAtEpochMs: Long,
    @SerialName("source_timestamp_epoch_ms") val sourceTimestampEpochMs: Long,
    @SerialName("duplicate_suppressed_count") val duplicateSuppressedCount: Int = 0
)

@Serializable
enum class JoinStatus {
    @SerialName("idle") IDLE,
    @SerialName("pending") PENDING,
    @SerialName("opened_destination") OPENED_DESTINATION,
    @SerialName("api_submitted") API_SUBMITTED,
    @SerialName("joined") JOINED,
    @SerialName("failed") FAILED,
    @SerialName("blocked_by_policy") BLOCKED_BY_POLICY,
    @SerialName("cooldown_skipped") COOLDOWN_SKIPPED,
    @SerialName("duplicate_prevented") DUPLICATE_PREVENTED
}

@Serializable
data class JoinAttempt(
    @SerialName("attempt_id") val attemptId: String,
    @SerialName("event_id") val eventId: String,
    @SerialName("idempotency_key") val idempotencyKey: String,
    val status: JoinStatus,
    @SerialName("destination_url") val destinationUrl: String? = null,
    @SerialName("action_taken") val actionTaken: String,
    val message: String,
    @SerialName("latency_ms") val latencyMs: Long? = null,
    @SerialName("http_status") val httpStatus: Int? = null,
    @SerialName("created_at_epoch_ms") val createdAtEpochMs: Long,
    @SerialName("updated_at_epoch_ms") val updatedAtEpochMs: Long
)

@Serializable
data class MonitorConfig(
    @SerialName("source_mode") val sourceMode: MonitorSourceMode = MonitorSourceMode.BOT_RELAY,
    @SerialName("relay_base_url") val relayBaseUrl: String = "",
    @SerialName("guild_id") val guildId: String = "",
    @SerialName("channel_id") val channelId: String = "",
    @SerialName("open_keywords") val openKeywords: List<String> = listOf(
        "queue open", "queue is open", "queue is now open", "queue now open",
        "queue opened", "queue has opened", "join now", "entries open", "registration open"
    ),
    @SerialName("close_keywords") val closeKeywords: List<String> = listOf(
        "queue closed", "queue is closed", "entries closed", "queue ended"
    ),
    @SerialName("paused_keywords") val pausedKeywords: List<String> = listOf("queue paused", "on hold"),
    @SerialName("full_keywords") val fullKeywords: List<String> = listOf("queue full", "capacity reached"),
    @SerialName("require_official_url") val requireOfficialUrl: Boolean = true,
    @SerialName("allowed_domains") val allowedDomains: List<String> = emptyList(),
    @SerialName("reconnect_base_delay_ms") val reconnectBaseDelayMs: Long = 1000L,
    @SerialName("reconnect_max_delay_ms") val reconnectMaxDelayMs: Long = 30000L,
    @SerialName("dedup_window_secs") val dedupWindowSecs: Long = 300L
)

@Serializable
data class AutoJoinSettings(
    val enabled: Boolean = false,
    @SerialName("auto_open_url") val autoOpenUrl: Boolean = true,
    @SerialName("use_operator_api") val useOperatorApi: Boolean = false,
    @SerialName("operator_api_url") val operatorApiUrl: String? = null,
    @SerialName("cooldown_seconds") val cooldownSeconds: Int = 15,
    @SerialName("prevent_duplicates") val preventDuplicates: Boolean = true,
    @SerialName("require_domain_allowlist") val requireDomainAllowlist: Boolean = false,
    @SerialName("respect_rate_limits") val respectRateLimits: Boolean = true
)

@Serializable
data class NotificationSettings(
    val enabled: Boolean = true,
    @SerialName("notify_on_queue_open") val notifyOnQueueOpen: Boolean = true,
    @SerialName("notify_on_queue_close") val notifyOnQueueClose: Boolean = false,
    @SerialName("notify_on_join_result") val notifyOnJoinResult: Boolean = true,
    @SerialName("notify_on_connection_drop") val notifyOnConnectionDrop: Boolean = true,
    @SerialName("sound_enabled") val soundEnabled: Boolean = true,
    @SerialName("high_priority_alerts") val highPriorityAlerts: Boolean = true
)

@Serializable
data class AppSettings(
    @SerialName("discord_client_id") val discordClientId: String = "",
    @SerialName("oauth_redirect_uri") val oauthRedirectUri: String = JabazConstants.DEFAULT_ANDROID_REDIRECT_URI,
    val monitor: MonitorConfig = MonitorConfig(),
    @SerialName("auto_join") val autoJoin: AutoJoinSettings = AutoJoinSettings(),
    val notifications: NotificationSettings = NotificationSettings(),
    @SerialName("minimize_to_tray") val minimizeToTray: Boolean = true,
    @SerialName("start_with_windows") val startWithWindows: Boolean = false,
    @SerialName("foreground_service_enabled") val foregroundServiceEnabled: Boolean = false,
    @SerialName("battery_saver_polling_minutes") val batterySaverPollingMinutes: Int = 15,
    @SerialName("cps_target") val cpsTarget: Int = 20,
    @SerialName("sync_enabled") val syncEnabled: Boolean = false,
    @SerialName("updated_at_epoch_ms") val updatedAtEpochMs: Long = 0L
)

@Serializable
enum class CpsBenchmarkMode {
    @SerialName("manual_input") MANUAL_INPUT,
    @SerialName("synthetic_timer") SYNTHETIC_TIMER
}

@Serializable
data class CpsBenchmarkConfig(
    @SerialName("target_cps") val targetCps: Int = 20,
    @SerialName("duration_secs") val durationSecs: Int = 10,
    val mode: CpsBenchmarkMode = CpsBenchmarkMode.MANUAL_INPUT
)

@Serializable
data class CpsBenchmarkStats(
    val mode: CpsBenchmarkMode,
    @SerialName("target_cps") val targetCps: Int,
    @SerialName("elapsed_ms") val elapsedMs: Long,
    @SerialName("total_events") val totalEvents: Long,
    @SerialName("current_cps") val currentCps: Double,
    @SerialName("average_cps") val averageCps: Double,
    @SerialName("peak_cps") val peakCps: Double,
    @SerialName("mean_interval_ms") val meanIntervalMs: Double,
    @SerialName("p95_jitter_ms") val p95JitterMs: Double,
    @SerialName("stability_percent") val stabilityPercent: Double,
    val running: Boolean,
    @SerialName("samples_cps") val samplesCps: List<Double>
)

@Serializable
enum class ActivityCategory {
    @SerialName("auth") AUTH,
    @SerialName("monitor") MONITOR,
    @SerialName("queue") QUEUE,
    @SerialName("join") JOIN,
    @SerialName("diagnostics") DIAGNOSTICS,
    @SerialName("settings") SETTINGS,
    @SerialName("security") SECURITY,
    @SerialName("sync") SYNC
}

@Serializable
enum class ActivitySeverity {
    @SerialName("info") INFO,
    @SerialName("success") SUCCESS,
    @SerialName("warning") WARNING,
    @SerialName("error") ERROR
}

@Serializable
data class ActivityLogEntry(
    val id: String,
    val category: ActivityCategory,
    val severity: ActivitySeverity,
    val title: String,
    val detail: String,
    @SerialName("timestamp_epoch_ms") val timestampEpochMs: Long
)

@Serializable
enum class DiagnosticStatus {
    @SerialName("pass") PASS,
    @SerialName("warn") WARN,
    @SerialName("fail") FAIL,
    @SerialName("unconfigured") UNCONFIGURED
}

@Serializable
data class DiagnosticCheck(
    val id: String,
    val name: String,
    val status: DiagnosticStatus,
    @SerialName("latency_ms") val latencyMs: Long? = null,
    val summary: String,
    val remediation: String? = null,
    @SerialName("checked_at_epoch_ms") val checkedAtEpochMs: Long
)

@Serializable
data class DashboardSnapshot(
    val auth: AuthSessionSummary = AuthSessionSummary(),
    @SerialName("monitor_state") val monitorState: MonitorConnectionState = MonitorConnectionState.IDLE,
    @SerialName("monitoring_uptime_secs") val monitoringUptimeSecs: Long = 0L,
    @SerialName("queue_status") val queueStatus: QueueStatus = QueueStatus.UNKNOWN,
    @SerialName("last_queue_event") val lastQueueEvent: QueueEvent? = null,
    @SerialName("last_join_attempt") val lastJoinAttempt: JoinAttempt? = null,
    @SerialName("auto_join") val autoJoin: AutoJoinSettings = AutoJoinSettings(),
    @SerialName("recent_activity") val recentActivity: List<ActivityLogEntry> = emptyList(),
    @SerialName("sync_revision") val syncRevision: Long = 0L
)

@Serializable
data class SyncEnvelope(
    @SerialName("device_id") val deviceId: String,
    val platform: String,
    val revision: Long,
    @SerialName("sent_at_epoch_ms") val sentAtEpochMs: Long,
    val settings: AppSettings? = null,
    val events: List<QueueEvent> = emptyList(),
    @SerialName("join_attempts") val joinAttempts: List<JoinAttempt> = emptyList()
)
