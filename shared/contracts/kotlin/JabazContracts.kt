package com.jabaz.queuejoiner.shared.contracts

import com.jabaz.queuejoiner.shared.models.MonitorConnectionState
import com.jabaz.queuejoiner.shared.models.QueueEvent
import com.jabaz.queuejoiner.shared.models.QueueStatus
import com.jabaz.queuejoiner.shared.models.SyncEnvelope
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

object RelayEndpoints {
    const val HEALTH = "/api/v1/health"
    const val STATUS = "/api/v1/status"
    const val EVENTS = "/api/v1/events"
    const val SYNC = "/api/v1/sync"
    const val WS = "/api/v1/ws"
}

@Serializable
data class RelayHealthResponse(
    val service: String,
    val version: String,
    val ok: Boolean,
    @SerialName("discord_gateway_connected") val discordGatewayConnected: Boolean,
    @SerialName("uptime_secs") val uptimeSecs: Long,
    @SerialName("configured_guild_id") val configuredGuildId: String? = null,
    @SerialName("configured_channel_id") val configuredChannelId: String? = null,
    @SerialName("timestamp_epoch_ms") val timestampEpochMs: Long
)

@Serializable
data class RelayStatusResponse(
    @SerialName("monitor_state") val monitorState: MonitorConnectionState,
    @SerialName("queue_status") val queueStatus: QueueStatus,
    @SerialName("uptime_secs") val uptimeSecs: Long,
    @SerialName("last_event") val lastEvent: QueueEvent? = null,
    @SerialName("sync_revision") val syncRevision: Long
)

@Serializable
data class RelayEventsResponse(
    val events: List<QueueEvent>,
    @SerialName("sync_revision") val syncRevision: Long
)

@Serializable
data class RelayWsEnvelope(
    val type: String,
    @SerialName("protocol_version") val protocolVersion: Int? = null,
    @SerialName("server_time_epoch_ms") val serverTimeEpochMs: Long? = null,
    @SerialName("queue_status") val queueStatus: QueueStatus? = null,
    @SerialName("monitor_state") val monitorState: MonitorConnectionState? = null,
    @SerialName("uptime_secs") val uptimeSecs: Long? = null,
    val event: QueueEvent? = null,
    val code: String? = null,
    val message: String? = null
)

@Serializable
data class RelayWsClientEnvelope(
    val type: String,
    @SerialName("guild_id") val guildId: String? = null,
    @SerialName("channel_id") val channelId: String? = null,
    @SerialName("client_time_epoch_ms") val clientTimeEpochMs: Long? = null
)

@Serializable
data class SyncResponse(
    val envelope: SyncEnvelope,
    @SerialName("merged_events_count") val mergedEventsCount: Int,
    @SerialName("merged_attempts_count") val mergedAttemptsCount: Int
)
