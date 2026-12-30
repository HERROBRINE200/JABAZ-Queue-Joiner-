package com.jabaz.queuejoiner.data

import android.content.Context
import android.content.SharedPreferences
import com.jabaz.queuejoiner.security.InputValidators
import com.jabaz.queuejoiner.security.KeyValueStorage
import com.jabaz.queuejoiner.security.SharedPrefsBacking
import com.jabaz.queuejoiner.shared.models.ActivityCategory
import com.jabaz.queuejoiner.shared.models.ActivityLogEntry
import com.jabaz.queuejoiner.shared.models.ActivitySeverity
import com.jabaz.queuejoiner.shared.models.AppSettings
import com.jabaz.queuejoiner.shared.models.AuthSessionSummary
import com.jabaz.queuejoiner.shared.models.JoinAttempt
import com.jabaz.queuejoiner.shared.models.JoinStatus
import com.jabaz.queuejoiner.shared.models.QueueEvent
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.util.UUID

class JabazLocalStore(private val backing: KeyValueStorage) {
    private val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }

    companion object {
        private const val KEY_SETTINGS = "settings_v1"
        private const val KEY_AUTH = "auth_summary_v1"
        private const val KEY_EVENTS = "queue_events_v1"
        private const val KEY_ATTEMPTS = "join_attempts_v1"
        private const val KEY_LOGS = "activity_logs_v1"
        private const val KEY_DEVICE_ID = "sync_device_id"
        private const val KEY_SYNC_REV = "sync_revision"

        fun create(context: Context): JabazLocalStore {
            val prefs: SharedPreferences =
                context.getSharedPreferences("jabaz_local_store", Context.MODE_PRIVATE)
            return JabazLocalStore(SharedPrefsBacking(prefs))
        }
    }

    fun loadSettings(): AppSettings {
        val raw = backing.getString(KEY_SETTINGS) ?: return AppSettings()
        return runCatching { json.decodeFromString<AppSettings>(raw) }.getOrDefault(AppSettings())
    }

    fun saveSettings(settings: AppSettings) {
        backing.putString(KEY_SETTINGS, json.encodeToString(settings))
    }

    fun loadAuthSummary(): AuthSessionSummary {
        val raw = backing.getString(KEY_AUTH) ?: return AuthSessionSummary()
        return runCatching { json.decodeFromString<AuthSessionSummary>(raw) }
            .getOrDefault(AuthSessionSummary())
    }

    fun saveAuthSummary(summary: AuthSessionSummary) {
        backing.putString(KEY_AUTH, json.encodeToString(summary))
    }

    fun listQueueEvents(limit: Int = 100): List<QueueEvent> {
        val raw = backing.getString(KEY_EVENTS) ?: return emptyList()
        return runCatching { json.decodeFromString<List<QueueEvent>>(raw) }
            .getOrDefault(emptyList())
            .take(limit)
    }

    fun insertQueueEvent(event: QueueEvent): Boolean {
        val cur = listQueueEvents(200).toMutableList()
        if (cur.any { it.idempotencyKey == event.idempotencyKey }) {
            return false
        }
        cur.add(0, event)
        backing.putString(KEY_EVENTS, json.encodeToString(cur.take(200)))
        return true
    }

    fun listJoinAttempts(limit: Int = 100): List<JoinAttempt> {
        val raw = backing.getString(KEY_ATTEMPTS) ?: return emptyList()
        return runCatching { json.decodeFromString<List<JoinAttempt>>(raw) }
            .getOrDefault(emptyList())
            .take(limit)
    }

    fun upsertJoinAttempt(attempt: JoinAttempt) {
        val cur = listJoinAttempts(200).toMutableList()
        val idx = cur.indexOfFirst { it.attemptId == attempt.attemptId }
        if (idx >= 0) {
            cur[idx] = attempt
        } else {
            cur.add(0, attempt)
        }
        backing.putString(KEY_ATTEMPTS, json.encodeToString(cur.take(200)))
    }

    fun hasAttemptedOrPendingJoin(idempotencyKey: String): Boolean {
        return listJoinAttempts(100).any {
            it.idempotencyKey == idempotencyKey && it.status in setOf(
                JoinStatus.PENDING,
                JoinStatus.OPENED_DESTINATION,
                JoinStatus.API_SUBMITTED,
                JoinStatus.JOINED
            )
        }
    }

    fun appendActivity(
        category: ActivityCategory,
        severity: ActivitySeverity,
        title: String,
        detail: String
    ): ActivityLogEntry {
        val entry = ActivityLogEntry(
            id = UUID.randomUUID().toString(),
            category = category,
            severity = severity,
            title = InputValidators.redactSecrets(title),
            detail = InputValidators.redactSecrets(detail),
            timestampEpochMs = System.currentTimeMillis()
        )
        val cur = listActivityLogs(200).toMutableList()
        cur.add(0, entry)
        backing.putString(KEY_LOGS, json.encodeToString(cur.take(200)))
        return entry
    }

    fun listActivityLogs(limit: Int = 200): List<ActivityLogEntry> {
        val raw = backing.getString(KEY_LOGS) ?: return emptyList()
        return runCatching { json.decodeFromString<List<ActivityLogEntry>>(raw) }
            .getOrDefault(emptyList())
            .take(limit)
    }

    fun clearActivityLogs() {
        backing.remove(KEY_LOGS)
    }

    fun getOrCreateDeviceId(): String {
        val existing = backing.getString(KEY_DEVICE_ID)
        if (!existing.isNullOrBlank()) return existing
        val id = UUID.randomUUID().toString()
        backing.putString(KEY_DEVICE_ID, id)
        return id
    }

    fun getSyncRevision(): Long = backing.getString(KEY_SYNC_REV)?.toLongOrNull() ?: 0L

    fun setSyncRevision(rev: Long) {
        backing.putString(KEY_SYNC_REV, rev.toString())
    }
}
