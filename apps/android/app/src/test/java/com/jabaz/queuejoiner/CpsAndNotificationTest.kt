package com.jabaz.queuejoiner

import android.Manifest
import android.app.Application
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import androidx.test.core.app.ApplicationProvider
import com.jabaz.queuejoiner.cps.CpsBenchmarkEngine
import com.jabaz.queuejoiner.notifications.JabazNotificationChannels
import com.jabaz.queuejoiner.notifications.NotificationDispatcher
import com.jabaz.queuejoiner.shared.models.CpsBenchmarkConfig
import com.jabaz.queuejoiner.shared.models.CpsBenchmarkMode
import com.jabaz.queuejoiner.shared.models.MonitorSourceMode
import com.jabaz.queuejoiner.shared.models.NotificationSettings
import com.jabaz.queuejoiner.shared.models.QueueDestinationKind
import com.jabaz.queuejoiner.shared.models.QueueEvent
import com.jabaz.queuejoiner.shared.models.QueueStatus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [Build.VERSION_CODES.TIRAMISU])
class CpsAndNotificationTest {

    @Test
    fun cpsBenchmarkEnforcesRangeAndComputesPrecisionMetrics() {
        val cps = CpsBenchmarkEngine()
        assertThrows(IllegalArgumentException::class.java) {
            cps.start(CpsBenchmarkConfig(targetCps = 0, durationSecs = 5, mode = CpsBenchmarkMode.MANUAL_INPUT))
        }
        assertThrows(IllegalArgumentException::class.java) {
            cps.start(CpsBenchmarkConfig(targetCps = 1001, durationSecs = 5, mode = CpsBenchmarkMode.MANUAL_INPUT))
        }

        cps.start(CpsBenchmarkConfig(targetCps = 1000, durationSecs = 10, mode = CpsBenchmarkMode.MANUAL_INPUT))
        val base = System.nanoTime()
        for (i in 0 until 10) {
            cps.recordAt(base + i * 100_000_000L) // 100ms intervals -> 10 CPS
        }
        val stats = cps.stop()
        assertEquals(10L, stats.totalEvents)
        assertEquals(1000, stats.targetCps)
        assertEquals(100.0, stats.meanIntervalMs, 0.05)
        assertTrue(stats.p95JitterMs < 0.05)
        assertTrue(stats.stabilityPercent > 99.0)
    }

    @Test
    fun androidNotificationsCreateChannelsRespectTogglesAndPostActionIntent() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)

        val dispatcher = NotificationDispatcher(app)
        dispatcher.ensureChannelsCreated()

        val nm = app.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val openChannel = nm.getNotificationChannel(JabazNotificationChannels.QUEUE_OPEN)
        val joinChannel = nm.getNotificationChannel(JabazNotificationChannels.JOIN_STATUS)
        val svcChannel = nm.getNotificationChannel(JabazNotificationChannels.MONITOR_SERVICE)
        assertNotNull(openChannel)
        assertNotNull(joinChannel)
        assertNotNull(svcChannel)
        assertEquals(NotificationManager.IMPORTANCE_HIGH, openChannel.importance)
        assertEquals(NotificationManager.IMPORTANCE_LOW, svcChannel.importance)

        val event = QueueEvent(
            eventId = "evt-notif-1",
            idempotencyKey = "k1",
            guildId = "111111111111111111",
            channelId = "222222222222222222",
            messageId = "333333333333333333",
            status = QueueStatus.OPEN,
            title = "Queue Open Alert",
            rawExcerpt = "Queue open now",
            destinationKind = QueueDestinationKind.OFFICIAL_URL,
            destinationUrl = "https://queue.jabaz.io/live",
            confidenceScore = 0.98,
            sourceMode = MonitorSourceMode.BOT_RELAY,
            detectedAtEpochMs = System.currentTimeMillis(),
            sourceTimestampEpochMs = System.currentTimeMillis()
        )

        // Suppressed when user turns off notifyOnQueueOpen
        assertFalse(
            dispatcher.notifyQueueEvent(
                event,
                NotificationSettings(enabled = true, notifyOnQueueOpen = false)
            )
        )

        // Posted when enabled and permitted
        assertTrue(
            dispatcher.notifyQueueEvent(
                event,
                NotificationSettings(enabled = true, notifyOnQueueOpen = true)
            )
        )
        val shadowNm = shadowOf(nm)
        assertEquals(1, shadowNm.allNotifications.size)
        val posted = shadowNm.allNotifications.first()
        assertEquals(1, posted.actions.size)
        assertEquals("Open Official Queue", posted.actions[0].title.toString())

        // Revoked permission prevents posting cleanly
        shadowOf(app).denyPermissions(Manifest.permission.POST_NOTIFICATIONS)
        assertFalse(
            dispatcher.notifyQueueEvent(
                event.copy(eventId = "evt-notif-2"),
                NotificationSettings(enabled = true, notifyOnQueueOpen = true)
            )
        )
    }
}
