package com.jabaz.queuejoiner.service

import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.IBinder
import androidx.core.content.ContextCompat
import com.jabaz.queuejoiner.JabazApplication
import com.jabaz.queuejoiner.notifications.JabazNotificationChannels
import com.jabaz.queuejoiner.notifications.NotificationDispatcher
import com.jabaz.queuejoiner.queue.MobileDestinationOpener
import com.jabaz.queuejoiner.queue.OpenResult
import com.jabaz.queuejoiner.queue.RelayMonitorClient
import com.jabaz.queuejoiner.shared.models.ActivityCategory
import com.jabaz.queuejoiner.shared.models.ActivitySeverity
import com.jabaz.queuejoiner.shared.models.MonitorConnectionState
import com.jabaz.queuejoiner.shared.models.QueueEvent
import com.jabaz.queuejoiner.shared.models.QueueStatus
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

class QueueMonitorForegroundService : Service() {
    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private lateinit var dispatcher: NotificationDispatcher

    companion object {
        const val ACTION_START = "com.jabaz.queuejoiner.action.START_MONITOR_SERVICE"
        const val ACTION_STOP = "com.jabaz.queuejoiner.action.STOP_MONITOR_SERVICE"

        fun startIfPermitted(context: Context) {
            val intent = Intent(context, QueueMonitorForegroundService::class.java).apply {
                action = ACTION_START
            }
            ContextCompat.startForegroundService(context, intent)
        }

        fun stop(context: Context) {
            val intent = Intent(context, QueueMonitorForegroundService::class.java).apply {
                action = ACTION_STOP
            }
            context.startService(intent)
        }
    }

    override fun onCreate() {
        super.onCreate()
        dispatcher = NotificationDispatcher(this)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            val app = application as JabazApplication
            app.relayClient.stop()
            app.updateMonitorStatus(MonitorConnectionState.IDLE)
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
            return START_NOT_STICKY
        }

        val app = application as JabazApplication
        val settings = app.localStore.loadSettings()
        if (!settings.foregroundServiceEnabled) {
            stopSelf()
            return START_NOT_STICKY
        }

        val stopIntent = PendingIntent.getService(
            this,
            99,
            Intent(this, QueueMonitorForegroundService::class.java).apply { action = ACTION_STOP },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        val notif = dispatcher.buildForegroundMonitorNotification(
            "Connected to ${settings.monitor.relayBaseUrl.ifBlank { "Bot Relay" }}",
            stopIntent
        )
        startForeground(JabazNotificationChannels.MONITOR_SERVICE_NOTIF_ID, notif)

        val secrets = runCatching { app.credentialStore.load() }.getOrNull()
        app.relayClient.start(
            scope = serviceScope,
            config = settings.monitor,
            relayApiKey = secrets?.relayApiKey,
            listener = object : RelayMonitorClient.Listener {
                override fun onStateChanged(state: MonitorConnectionState, detail: String) {
                    app.updateMonitorStatus(state)
                    app.localStore.appendActivity(
                        ActivityCategory.MONITOR,
                        if (state == MonitorConnectionState.ACTIVE) ActivitySeverity.SUCCESS else ActivitySeverity.WARNING,
                        "Service Monitor ${state.name}",
                        detail
                    )
                }

                override fun onQueueEvent(event: QueueEvent) {
                    val inserted = app.localStore.insertQueueEvent(event)
                    if (!inserted) return
                    val curSettings = app.localStore.loadSettings()
                    dispatcher.notifyQueueEvent(event, curSettings.notifications)
                    if (event.status == QueueStatus.OPEN && curSettings.autoJoin.enabled) {
                        serviceScope.launch {
                            val token = runCatching { app.credentialStore.load().operatorApiToken }.getOrNull()
                            val attempt = app.autoJoinManager.handleQueueEvent(
                                event = event,
                                settings = curSettings,
                                operatorApiToken = token,
                                opener = MobileDestinationOpener { _, _ ->
                                    // Android background launch restriction: defer to notification tap action
                                    OpenResult.DeferredToNotificationAction
                                },
                                isAppInForeground = false
                            )
                            dispatcher.notifyJoinAttempt(attempt, curSettings.notifications)
                            app.refreshState()
                        }
                    } else {
                        app.refreshState()
                    }
                }

                override fun onQueueStatusSynced(status: QueueStatus) {
                    app.updateQueueStatus(status)
                }
            }
        )

        return START_STICKY
    }

    override fun onDestroy() {
        serviceScope.cancel()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null
}
