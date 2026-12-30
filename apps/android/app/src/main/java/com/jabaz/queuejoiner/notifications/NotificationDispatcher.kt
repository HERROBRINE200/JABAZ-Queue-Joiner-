package com.jabaz.queuejoiner.notifications

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import com.jabaz.queuejoiner.MainActivity
import com.jabaz.queuejoiner.R
import com.jabaz.queuejoiner.shared.models.JoinAttempt
import com.jabaz.queuejoiner.shared.models.NotificationSettings
import com.jabaz.queuejoiner.shared.models.QueueEvent
import com.jabaz.queuejoiner.shared.models.QueueStatus

object JabazNotificationChannels {
    const val QUEUE_OPEN = "jabaz_queue_open"
    const val JOIN_STATUS = "jabaz_join_status"
    const val MONITOR_SERVICE = "jabaz_monitor_service"
    const val MONITOR_SERVICE_NOTIF_ID = 1001
}

class NotificationDispatcher(private val context: Context) {

    fun ensureChannelsCreated() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

        val openChannel = NotificationChannel(
            JabazNotificationChannels.QUEUE_OPEN,
            context.getString(R.string.notif_channel_queue_open),
            NotificationManager.IMPORTANCE_HIGH
        ).apply {
            description = context.getString(R.string.notif_channel_queue_open_desc)
            enableVibration(true)
        }

        val joinChannel = NotificationChannel(
            JabazNotificationChannels.JOIN_STATUS,
            context.getString(R.string.notif_channel_join_status),
            NotificationManager.IMPORTANCE_DEFAULT
        ).apply {
            description = context.getString(R.string.notif_channel_join_status_desc)
        }

        val serviceChannel = NotificationChannel(
            JabazNotificationChannels.MONITOR_SERVICE,
            context.getString(R.string.notif_channel_monitor_service),
            NotificationManager.IMPORTANCE_LOW
        ).apply {
            description = context.getString(R.string.notif_channel_monitor_service_desc)
            setShowBadge(false)
        }

        nm.createNotificationChannels(listOf(openChannel, joinChannel, serviceChannel))
    }

    fun hasNotificationPermission(): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) ==
                PackageManager.PERMISSION_GRANTED
        } else {
            true
        }
    }

    fun notifyQueueEvent(event: QueueEvent, settings: NotificationSettings): Boolean {
        if (!settings.enabled || !hasNotificationPermission()) return false
        if (event.status == QueueStatus.OPEN && !settings.notifyOnQueueOpen) return false
        if (event.status == QueueStatus.CLOSED && !settings.notifyOnQueueClose) return false
        if (event.status != QueueStatus.OPEN && event.status != QueueStatus.CLOSED) return false

        ensureChannelsCreated()
        val channelId = JabazNotificationChannels.QUEUE_OPEN
        val openAppIntent = Intent(context, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val contentPending = PendingIntent.getActivity(
            context,
            event.eventId.hashCode(),
            openAppIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        val builder = NotificationCompat.Builder(context, channelId)
            .setSmallIcon(android.R.drawable.stat_notify_sync)
            .setContentTitle(
                if (event.status == QueueStatus.OPEN) "JABAZ: Queue Open!" else "JABAZ: Queue Closed"
            )
            .setContentText(event.destinationUrl ?: event.title)
            .setStyle(NotificationCompat.BigTextStyle().bigText(event.rawExcerpt))
            .setPriority(
                if (settings.highPriorityAlerts && event.status == QueueStatus.OPEN) {
                    NotificationCompat.PRIORITY_HIGH
                } else {
                    NotificationCompat.PRIORITY_DEFAULT
                }
            )
            .setAutoCancel(true)
            .setContentIntent(contentPending)

        if (!settings.soundEnabled) {
            builder.setSilent(true)
        }

        if (event.status == QueueStatus.OPEN && !event.destinationUrl.isNullOrBlank()) {
            val joinIntent = Intent(Intent.ACTION_VIEW, Uri.parse(event.destinationUrl))
            val joinPending = PendingIntent.getActivity(
                context,
                (event.eventId + "_open").hashCode(),
                joinIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            builder.addAction(0, "Open Official Queue", joinPending)
        }

        return runCatching {
            NotificationManagerCompat.from(context).notify(event.eventId.hashCode(), builder.build())
            true
        }.getOrDefault(false)
    }

    fun notifyJoinAttempt(attempt: JoinAttempt, settings: NotificationSettings): Boolean {
        if (!settings.enabled || !settings.notifyOnJoinResult || !hasNotificationPermission()) {
            return false
        }
        ensureChannelsCreated()
        val builder = NotificationCompat.Builder(context, JabazNotificationChannels.JOIN_STATUS)
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .setContentTitle("JABAZ Join: ${attempt.status.name.replace('_', ' ')}")
            .setContentText(attempt.message)
            .setAutoCancel(true)
        if (!settings.soundEnabled) builder.setSilent(true)

        return runCatching {
            NotificationManagerCompat.from(context).notify(attempt.attemptId.hashCode(), builder.build())
            true
        }.getOrDefault(false)
    }

    fun buildForegroundMonitorNotification(
        statusText: String,
        stopIntent: PendingIntent
    ): Notification {
        ensureChannelsCreated()
        val openIntent = PendingIntent.getActivity(
            context,
            0,
            Intent(context, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        return NotificationCompat.Builder(context, JabazNotificationChannels.MONITOR_SERVICE)
            .setSmallIcon(android.R.drawable.ic_popup_sync)
            .setContentTitle("JABAZ Queue Monitor Active")
            .setContentText(statusText)
            .setOngoing(true)
            .setSilent(true)
            .setContentIntent(openIntent)
            .addAction(0, "Stop Monitoring", stopIntent)
            .build()
    }
}
