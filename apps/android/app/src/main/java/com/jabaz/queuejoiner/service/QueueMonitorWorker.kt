package com.jabaz.queuejoiner.service

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.jabaz.queuejoiner.JabazApplication
import com.jabaz.queuejoiner.notifications.NotificationDispatcher
import com.jabaz.queuejoiner.shared.models.JabazConstants
import java.util.concurrent.TimeUnit

/**
 * Battery-efficient periodic monitor check honoring Android WorkManager >= 15 minute minimum window.
 */
class QueueMonitorWorker(
    appContext: Context,
    params: WorkerParameters
) : CoroutineWorker(appContext, params) {

    override suspend fun doWork(): Result {
        val app = applicationContext as? JabazApplication ?: return Result.success()
        val settings = app.localStore.loadSettings()
        if (settings.monitor.relayBaseUrl.isBlank()) {
            return Result.success()
        }
        val secrets = runCatching { app.credentialStore.load() }.getOrNull()
        val res = app.relayClient.fetchRecentEvents(settings.monitor.relayBaseUrl, secrets?.relayApiKey)
        res.onSuccess { payload ->
            val dispatcher = NotificationDispatcher(applicationContext)
            payload.events.forEach { evt ->
                if (app.localStore.insertQueueEvent(evt)) {
                    dispatcher.notifyQueueEvent(evt, settings.notifications)
                }
            }
            app.refreshState()
        }
        return if (res.isSuccess) Result.success() else Result.retry()
    }

    companion object {
        private const val WORK_NAME = "jabaz_battery_efficient_queue_poll"

        fun schedule(context: Context, intervalMinutes: Int) {
            val mins = intervalMinutes.coerceAtLeast(JabazConstants.MIN_WORKMANAGER_POLL_MINUTES).toLong()
            val constraints = Constraints.Builder()
                .setRequiredNetworkType(NetworkType.CONNECTED)
                .setRequiresBatteryNotLow(true)
                .build()
            val req = PeriodicWorkRequestBuilder<QueueMonitorWorker>(mins, TimeUnit.MINUTES)
                .setConstraints(constraints)
                .build()
            WorkManager.getInstance(context).enqueueUniquePeriodicWork(
                WORK_NAME,
                ExistingPeriodicWorkPolicy.UPDATE,
                req
            )
        }

        fun cancel(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork(WORK_NAME)
        }
    }
}
