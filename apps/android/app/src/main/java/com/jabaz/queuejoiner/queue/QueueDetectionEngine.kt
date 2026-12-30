package com.jabaz.queuejoiner.queue

import com.jabaz.queuejoiner.security.InputValidators
import com.jabaz.queuejoiner.shared.models.MonitorConfig
import com.jabaz.queuejoiner.shared.models.MonitorSourceMode
import com.jabaz.queuejoiner.shared.models.QueueDestinationKind
import com.jabaz.queuejoiner.shared.models.QueueEvent
import com.jabaz.queuejoiner.shared.models.QueueStatus
import java.security.MessageDigest
import java.util.UUID

data class AnnouncementInput(
    val guildId: String,
    val channelId: String,
    val messageId: String,
    val authorId: String? = null,
    val authorName: String? = null,
    val content: String,
    val embedTitles: List<String> = emptyList(),
    val embedDescriptions: List<String> = emptyList(),
    val embedUrls: List<String> = emptyList(),
    val componentUrls: List<String> = emptyList(),
    val timestampEpochMs: Long,
    val sourceMode: MonitorSourceMode = MonitorSourceMode.BOT_RELAY
)

sealed class QueueEvaluationOutcome {
    data class Accepted(val event: QueueEvent) : QueueEvaluationOutcome()
    data class DuplicateSuppressed(val idempotencyKey: String, val count: Int) : QueueEvaluationOutcome()
    data class Filtered(val reason: String) : QueueEvaluationOutcome()
}

class QueueDetectionEngine(private var config: MonitorConfig) {
    private data class DedupEntry(val detectedAtMs: Long, var count: Int)

    private val dedupByKey = LinkedHashMap<String, DedupEntry>()
    private val seenMessageStates = LinkedHashMap<String, QueueStatus>()
    var currentStatus: QueueStatus = QueueStatus.UNKNOWN
        private set

    private val urlRegex = Regex("(?i)\\b((?:https?|javascript|data|file)://[^\\s<>\"')\\]]+|javascript:[^\\s<>\"')\\]]+)")

    fun updateConfig(next: MonitorConfig) {
        config = next
    }

    fun evaluate(input: AnnouncementInput, nowEpochMs: Long = System.currentTimeMillis()): QueueEvaluationOutcome {
        if (input.messageId.isBlank()) {
            return QueueEvaluationOutcome.Filtered("Missing message ID")
        }
        if (config.guildId.isNotBlank() && input.guildId.trim() != config.guildId.trim()) {
            return QueueEvaluationOutcome.Filtered("Guild mismatch")
        }
        if (config.channelId.isNotBlank() && input.channelId.trim() != config.channelId.trim()) {
            return QueueEvaluationOutcome.Filtered("Channel mismatch")
        }
        if (input.timestampEpochMs <= 0L || (nowEpochMs - input.timestampEpochMs) > 86_400_000L) {
            return QueueEvaluationOutcome.Filtered("Stale or invalid event timestamp")
        }

        val combinedText = buildList {
            if (input.content.isNotBlank()) add(input.content.trim())
            addAll(input.embedTitles.map { it.trim() }.filter { it.isNotEmpty() })
            addAll(input.embedDescriptions.map { it.trim() }.filter { it.isNotEmpty() })
        }.joinToString("\n")

        if (combinedText.isBlank() && input.embedUrls.isEmpty() && input.componentUrls.isEmpty()) {
            return QueueEvaluationOutcome.Filtered("Empty announcement")
        }

        val (status, confidence) = classifyStatus(combinedText)
        if (status == QueueStatus.UNKNOWN) {
            return QueueEvaluationOutcome.Filtered("No recognizable queue status signal")
        }

        val (destKind, destUrl, urlErr) = extractUrl(input, combinedText)
        if (status == QueueStatus.OPEN && config.requireOfficialUrl && destUrl == null) {
            return QueueEvaluationOutcome.Filtered(urlErr ?: "Missing valid HTTPS destination URL")
        }

        val idempotencyKey = computeIdempotencyKey(
            input.guildId, input.channelId, input.messageId, status, destUrl
        )
        evictExpired(nowEpochMs)

        dedupByKey[idempotencyKey]?.let { existing ->
            existing.count += 1
            return QueueEvaluationOutcome.DuplicateSuppressed(idempotencyKey, existing.count)
        }

        val transitionKey = computeTransitionKey(input.guildId, input.channelId, status, destUrl)
        if (status == QueueStatus.OPEN) {
            dedupByKey[transitionKey]?.let { existing ->
                existing.count += 1
                return QueueEvaluationOutcome.DuplicateSuppressed(transitionKey, existing.count)
            }
        }

        if (seenMessageStates[input.messageId] == status) {
            return QueueEvaluationOutcome.DuplicateSuppressed(idempotencyKey, 1)
        }

        val title = input.embedTitles.firstOrNull { it.isNotBlank() } ?: when (status) {
            QueueStatus.OPEN -> "Queue Opened"
            QueueStatus.CLOSING -> "Queue Closing"
            QueueStatus.CLOSED -> "Queue Closed"
            QueueStatus.PAUSED -> "Queue Paused"
            QueueStatus.FULL -> "Queue Full"
            QueueStatus.UNKNOWN -> "Queue Update"
        }

        val event = QueueEvent(
            eventId = UUID.randomUUID().toString(),
            idempotencyKey = idempotencyKey,
            guildId = input.guildId,
            channelId = input.channelId,
            messageId = input.messageId,
            authorId = input.authorId,
            authorName = input.authorName,
            status = status,
            title = title,
            rawExcerpt = combinedText.replace(Regex("\\s+"), " ").take(220),
            destinationKind = destKind,
            destinationUrl = destUrl,
            confidenceScore = confidence,
            sourceMode = input.sourceMode,
            detectedAtEpochMs = nowEpochMs,
            sourceTimestampEpochMs = input.timestampEpochMs,
            duplicateSuppressedCount = 0
        )

        dedupByKey[idempotencyKey] = DedupEntry(nowEpochMs, 0)
        if (status == QueueStatus.OPEN) {
            dedupByKey[transitionKey] = DedupEntry(nowEpochMs, 0)
        } else {
            dedupByKey.keys.removeAll { it.startsWith("transition:") }
        }
        seenMessageStates[input.messageId] = status
        currentStatus = status
        return QueueEvaluationOutcome.Accepted(event)
    }

    private fun classifyStatus(text: String): Pair<QueueStatus, Double> {
        val lower = text.lowercase()
        if ("not open" in lower || "isn't open" in lower || "no longer open" in lower) {
            return QueueStatus.CLOSED to 0.92
        }
        if (matchesAny(lower, config.closeKeywords)) return QueueStatus.CLOSED to 0.94
        if (matchesAny(lower, config.fullKeywords)) return QueueStatus.FULL to 0.90
        if (matchesAny(lower, config.pausedKeywords)) return QueueStatus.PAUSED to 0.88
        if ("closing soon" in lower || "last chance" in lower) return QueueStatus.CLOSING to 0.84
        if (matchesAny(lower, config.openKeywords)) return QueueStatus.OPEN to 0.95
        if (Regex("\\bqueue\\b.{0,24}\\bopen(?:ed|ing)?\\b").containsMatchIn(lower)) {
            return QueueStatus.OPEN to 0.90
        }
        return QueueStatus.UNKNOWN to 0.0
    }

    private fun extractUrl(input: AnnouncementInput, combinedText: String): Triple<QueueDestinationKind, String?, String?> {
        val candidates = buildList {
            input.componentUrls.forEach { add(QueueDestinationKind.DISCORD_INTERACTION to it) }
            input.embedUrls.forEach { add(QueueDestinationKind.OFFICIAL_URL to it) }
            urlRegex.findAll(combinedText).forEach { add(QueueDestinationKind.OFFICIAL_URL to it.value) }
        }
        var lastError: String? = null
        for ((kind, raw) in candidates) {
            val cleaned = raw.trimEnd('.', ',', ';', ')', ']')
            val res = InputValidators.validateDestinationUrl(
                cleaned,
                config.allowedDomains,
                config.allowedDomains.isNotEmpty()
            )
            if (res.isSuccess) {
                return Triple(kind, res.getOrThrow(), null)
            } else {
                lastError = res.exceptionOrNull()?.message
            }
        }
        return Triple(QueueDestinationKind.NONE, null, lastError)
    }

    private fun evictExpired(nowMs: Long) {
        val windowMs = config.dedupWindowSecs * 1000L
        dedupByKey.entries.removeIf { (nowMs - it.value.detectedAtMs) > windowMs }
    }

    private fun matchesAny(haystack: String, keywords: List<String>): Boolean =
        keywords.map { it.trim().lowercase() }.filter { it.isNotEmpty() }.any { it in haystack }

    companion object {
        fun computeIdempotencyKey(
            guildId: String,
            channelId: String,
            messageId: String,
            status: QueueStatus,
            destinationUrl: String?
        ): String {
            val digest = MessageDigest.getInstance("SHA-256")
            val raw = "${guildId.trim()}|${channelId.trim()}|${messageId.trim()}|${status.name}|${destinationUrl.orEmpty().trim()}"
            return digest.digest(raw.toByteArray()).joinToString("") { "%02x".format(it) }
        }

        private fun computeTransitionKey(
            guildId: String,
            channelId: String,
            status: QueueStatus,
            destinationUrl: String?
        ): String {
            val digest = MessageDigest.getInstance("SHA-256")
            val raw = "${guildId.trim()}|${channelId.trim()}|${status.name}|${destinationUrl.orEmpty().trim()}"
            return "transition:" + digest.digest(raw.toByteArray()).joinToString("") { "%02x".format(it) }
        }

        fun computeReconnectBackoffMs(attempt: Int, baseMs: Long = 1000L, maxMs: Long = 30000L): Long {
            val shift = attempt.coerceIn(0, 10)
            return (baseMs shl shift).coerceAtMost(maxMs.coerceAtLeast(baseMs))
        }
    }
}
