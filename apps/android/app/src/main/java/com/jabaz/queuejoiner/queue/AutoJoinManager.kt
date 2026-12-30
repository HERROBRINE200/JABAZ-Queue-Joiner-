package com.jabaz.queuejoiner.queue

import com.jabaz.queuejoiner.data.JabazLocalStore
import com.jabaz.queuejoiner.security.InputValidators
import com.jabaz.queuejoiner.shared.models.ActivityCategory
import com.jabaz.queuejoiner.shared.models.ActivitySeverity
import com.jabaz.queuejoiner.shared.models.AppSettings
import com.jabaz.queuejoiner.shared.models.JoinAttempt
import com.jabaz.queuejoiner.shared.models.JoinStatus
import com.jabaz.queuejoiner.shared.models.QueueEvent
import com.jabaz.queuejoiner.shared.models.QueueStatus
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.util.UUID

fun interface MobileDestinationOpener {
    fun openDestination(url: String, isAppInForeground: Boolean): OpenResult
}

sealed class OpenResult {
    data object OpenedImmediately : OpenResult()
    data object DeferredToNotificationAction : OpenResult()
    data class Failed(val reason: String) : OpenResult()
}

class AutoJoinManager(
    private val store: JabazLocalStore,
    private val http: OkHttpClient = OkHttpClient()
) {
    private val inFlightKeys = LinkedHashSet<String>()
    private var lastAttemptEpochMs: Long? = null
    private var rateLimitedUntilEpochMs: Long? = null

    suspend fun handleQueueEvent(
        event: QueueEvent,
        settings: AppSettings,
        operatorApiToken: String?,
        opener: MobileDestinationOpener,
        isAppInForeground: Boolean,
        isManualOverride: Boolean = false,
        nowEpochMs: Long = System.currentTimeMillis()
    ): JoinAttempt {
        val startedNs = System.nanoTime()
        val attemptId = UUID.randomUUID().toString()

        if (event.status != QueueStatus.OPEN && !isManualOverride) {
            return recordAttempt(
                JoinAttempt(
                    attemptId = attemptId,
                    eventId = event.eventId,
                    idempotencyKey = event.idempotencyKey,
                    status = JoinStatus.BLOCKED_BY_POLICY,
                    destinationUrl = event.destinationUrl,
                    actionTaken = "none",
                    message = "Queue status is ${event.status}; join skipped.",
                    latencyMs = 0,
                    createdAtEpochMs = nowEpochMs,
                    updatedAtEpochMs = nowEpochMs
                )
            )
        }

        if (!settings.autoJoin.enabled && !isManualOverride) {
            return recordAttempt(
                JoinAttempt(
                    attemptId = attemptId,
                    eventId = event.eventId,
                    idempotencyKey = event.idempotencyKey,
                    status = JoinStatus.BLOCKED_BY_POLICY,
                    destinationUrl = event.destinationUrl,
                    actionTaken = "paused",
                    message = "Auto-join is disabled; logged for manual action.",
                    latencyMs = 0,
                    createdAtEpochMs = nowEpochMs,
                    updatedAtEpochMs = nowEpochMs
                )
            )
        }

        if (settings.autoJoin.preventDuplicates) {
            val dupInMemory = !inFlightKeys.add(event.idempotencyKey)
            val dupInStore = store.hasAttemptedOrPendingJoin(event.idempotencyKey)
            if (dupInMemory || dupInStore) {
                return recordAttempt(
                    JoinAttempt(
                        attemptId = attemptId,
                        eventId = event.eventId,
                        idempotencyKey = event.idempotencyKey,
                        status = JoinStatus.DUPLICATE_PREVENTED,
                        destinationUrl = event.destinationUrl,
                        actionTaken = "dedup_guard",
                        message = "Duplicate join request prevented for this queue opening.",
                        latencyMs = elapsedMs(startedNs),
                        createdAtEpochMs = nowEpochMs,
                        updatedAtEpochMs = nowEpochMs
                    )
                )
            }
        }

        if (settings.autoJoin.respectRateLimits) {
            val until = rateLimitedUntilEpochMs
            if (until != null && nowEpochMs < until) {
                inFlightKeys.remove(event.idempotencyKey)
                val waitSecs = ((until - nowEpochMs) / 1000L).coerceAtLeast(1L)
                return recordAttempt(
                    JoinAttempt(
                        attemptId = attemptId,
                        eventId = event.eventId,
                        idempotencyKey = event.idempotencyKey,
                        status = JoinStatus.COOLDOWN_SKIPPED,
                        destinationUrl = event.destinationUrl,
                        actionTaken = "rate_limit_backoff",
                        message = "Deferred by operator HTTP 429 rate limit (${waitSecs}s remaining).",
                        latencyMs = elapsedMs(startedNs),
                        httpStatus = 429,
                        createdAtEpochMs = nowEpochMs,
                        updatedAtEpochMs = nowEpochMs
                    )
                )
            }
        }

        if (!isManualOverride) {
            val prev = lastAttemptEpochMs
            val cooldownMs = settings.autoJoin.cooldownSeconds * 1000L
            if (prev != null && (nowEpochMs - prev) < cooldownMs) {
                inFlightKeys.remove(event.idempotencyKey)
                val rem = ((cooldownMs - (nowEpochMs - prev)) / 1000L).coerceAtLeast(1L)
                return recordAttempt(
                    JoinAttempt(
                        attemptId = attemptId,
                        eventId = event.eventId,
                        idempotencyKey = event.idempotencyKey,
                        status = JoinStatus.COOLDOWN_SKIPPED,
                        destinationUrl = event.destinationUrl,
                        actionTaken = "cooldown_guard",
                        message = "Skipped due to operator cooldown window (${rem}s remaining).",
                        latencyMs = elapsedMs(startedNs),
                        createdAtEpochMs = nowEpochMs,
                        updatedAtEpochMs = nowEpochMs
                    )
                )
            }
        }

        val validatedUrl = if (event.destinationUrl != null) {
            val res = InputValidators.validateDestinationUrl(
                event.destinationUrl,
                settings.monitor.allowedDomains,
                settings.autoJoin.requireDomainAllowlist
            )
            if (res.isFailure) {
                inFlightKeys.remove(event.idempotencyKey)
                return recordAttempt(
                    JoinAttempt(
                        attemptId = attemptId,
                        eventId = event.eventId,
                        idempotencyKey = event.idempotencyKey,
                        status = JoinStatus.BLOCKED_BY_POLICY,
                        destinationUrl = event.destinationUrl,
                        actionTaken = "policy_block",
                        message = res.exceptionOrNull()?.message ?: "Blocked by URL policy",
                        latencyMs = elapsedMs(startedNs),
                        createdAtEpochMs = nowEpochMs,
                        updatedAtEpochMs = nowEpochMs
                    )
                )
            }
            res.getOrThrow()
        } else null

        store.upsertJoinAttempt(
            JoinAttempt(
                attemptId = attemptId,
                eventId = event.eventId,
                idempotencyKey = event.idempotencyKey,
                status = JoinStatus.PENDING,
                destinationUrl = validatedUrl,
                actionTaken = "dispatching",
                message = "Executing legitimate queue join workflow...",
                createdAtEpochMs = nowEpochMs,
                updatedAtEpochMs = nowEpochMs
            )
        )
        lastAttemptEpochMs = nowEpochMs

        var finalStatus = JoinStatus.FAILED
        var actionTaken = "none"
        var message = "No permitted join action was enabled."
        var httpCode: Int? = null

        val apiUrl = settings.autoJoin.operatorApiUrl?.trim()?.takeIf { it.isNotEmpty() }
        if (settings.autoJoin.useOperatorApi && apiUrl != null) {
            val validApi = InputValidators.validateDestinationUrl(apiUrl, emptyList(), false)
            if (validApi.isSuccess) {
                actionTaken = "operator_api_post"
                val jsonPayload = Json.encodeToString(
                    buildJsonObject {
                        put("event_id", event.eventId)
                        put("idempotency_key", event.idempotencyKey)
                        put("guild_id", event.guildId)
                        put("channel_id", event.channelId)
                        validatedUrl?.let { put("destination_url", it) }
                    }
                )
                withContext(Dispatchers.IO) {
                    val reqBuilder = Request.Builder()
                        .url(validApi.getOrThrow())
                        .post(jsonPayload.toRequestBody("application/json".toMediaType()))
                    if (!operatorApiToken.isNullOrBlank()) {
                        reqBuilder.header("Authorization", "Bearer ${operatorApiToken.trim()}")
                    }
                    runCatching {
                        http.newCall(reqBuilder.build()).execute().use { resp ->
                            httpCode = resp.code
                            if (resp.code == 429) {
                                val retry = resp.header("Retry-After")?.toLongOrNull()?.coerceIn(1L, 300L) ?: 30L
                                rateLimitedUntilEpochMs = nowEpochMs + retry * 1000L
                                finalStatus = JoinStatus.FAILED
                                message = "Operator API rate-limited (HTTP 429). Respecting Retry-After (${retry}s)."
                            } else if (resp.isSuccessful) {
                                finalStatus = JoinStatus.API_SUBMITTED
                                message = "Official operator API accepted queue join (HTTP ${resp.code})."
                            } else {
                                finalStatus = JoinStatus.FAILED
                                message = "Operator API rejected queue join (HTTP ${resp.code})."
                            }
                        }
                    }.onFailure { err ->
                        finalStatus = JoinStatus.FAILED
                        message = "Operator API error: ${InputValidators.redactSecrets(err.message.orEmpty())}"
                    }
                }
            } else {
                finalStatus = JoinStatus.BLOCKED_BY_POLICY
                message = "Invalid operator API URL"
            }
        }

        if ((settings.autoJoin.autoOpenUrl || isManualOverride) && validatedUrl != null) {
            when (val openRes = opener.openDestination(validatedUrl, isAppInForeground)) {
                is OpenResult.OpenedImmediately -> {
                    if (finalStatus == JoinStatus.API_SUBMITTED) {
                        finalStatus = JoinStatus.JOINED
                        actionTaken = "operator_api+custom_tab"
                        message = "Submitted operator API & opened official URL: $validatedUrl"
                    } else {
                        finalStatus = JoinStatus.OPENED_DESTINATION
                        actionTaken = "custom_tab_open"
                        message = "Opened official queue destination: $validatedUrl"
                    }
                }
                is OpenResult.DeferredToNotificationAction -> {
                    if (finalStatus != JoinStatus.API_SUBMITTED) {
                        finalStatus = JoinStatus.PENDING
                        actionTaken = "notification_action_ready"
                        message = "App backgrounded (Android restriction); tap heads-up alert to open: $validatedUrl"
                    }
                }
                is OpenResult.Failed -> {
                    if (finalStatus != JoinStatus.API_SUBMITTED) {
                        finalStatus = JoinStatus.FAILED
                        actionTaken = "open_failed"
                        message = "Failed to open official URL: ${openRes.reason}"
                    }
                }
            }
        }

        if (finalStatus == JoinStatus.FAILED || finalStatus == JoinStatus.BLOCKED_BY_POLICY) {
            inFlightKeys.remove(event.idempotencyKey)
        }

        val finalAttempt = JoinAttempt(
            attemptId = attemptId,
            eventId = event.eventId,
            idempotencyKey = event.idempotencyKey,
            status = finalStatus,
            destinationUrl = validatedUrl,
            actionTaken = actionTaken,
            message = InputValidators.redactSecrets(message),
            latencyMs = elapsedMs(startedNs),
            httpStatus = httpCode,
            createdAtEpochMs = nowEpochMs,
            updatedAtEpochMs = System.currentTimeMillis().coerceAtLeast(nowEpochMs)
        )
        return recordAttempt(finalAttempt)
    }

    private fun recordAttempt(attempt: JoinAttempt): JoinAttempt {
        store.upsertJoinAttempt(attempt)
        val sev = when (attempt.status) {
            JoinStatus.JOINED, JoinStatus.OPENED_DESTINATION, JoinStatus.API_SUBMITTED -> ActivitySeverity.SUCCESS
            JoinStatus.FAILED, JoinStatus.BLOCKED_BY_POLICY -> ActivitySeverity.ERROR
            else -> ActivitySeverity.WARNING
        }
        store.appendActivity(ActivityCategory.JOIN, sev, "Join ${attempt.status.name}", attempt.message)
        return attempt
    }

    private fun elapsedMs(startNs: Long): Long = ((System.nanoTime() - startNs) / 1_000_000L).coerceAtLeast(0L)
}
