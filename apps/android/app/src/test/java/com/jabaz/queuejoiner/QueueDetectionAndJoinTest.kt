package com.jabaz.queuejoiner

import com.jabaz.queuejoiner.data.JabazLocalStore
import com.jabaz.queuejoiner.queue.AnnouncementInput
import com.jabaz.queuejoiner.queue.AutoJoinManager
import com.jabaz.queuejoiner.queue.MobileDestinationOpener
import com.jabaz.queuejoiner.queue.OpenResult
import com.jabaz.queuejoiner.queue.QueueDetectionEngine
import com.jabaz.queuejoiner.queue.QueueEvaluationOutcome
import com.jabaz.queuejoiner.security.InMemoryBacking
import com.jabaz.queuejoiner.shared.models.AppSettings
import com.jabaz.queuejoiner.shared.models.AutoJoinSettings
import com.jabaz.queuejoiner.shared.models.JoinStatus
import com.jabaz.queuejoiner.shared.models.MonitorConfig
import com.jabaz.queuejoiner.shared.models.QueueStatus
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class QueueDetectionAndJoinTest {

    private fun testConfig() = MonitorConfig(
        guildId = "111111111111111111",
        channelId = "222222222222222222",
        allowedDomains = listOf("queue.jabaz.io"),
        dedupWindowSecs = 300
    )

    @Test
    fun detectsOpenFiltersInvalidAndDeduplicates() {
        val engine = QueueDetectionEngine(testConfig())
        val now = 1_700_000_000_000L

        val openPayload = AnnouncementInput(
            guildId = "111111111111111111",
            channelId = "222222222222222222",
            messageId = "msg-1",
            content = "Queue open now!",
            componentUrls = listOf("https://queue.jabaz.io/enter"),
            timestampEpochMs = now
        )
        val first = engine.evaluate(openPayload, now)
        assertTrue(first is QueueEvaluationOutcome.Accepted)
        assertEquals(QueueStatus.OPEN, (first as QueueEvaluationOutcome.Accepted).event.status)

        // Duplicate suppressed
        val dup = engine.evaluate(openPayload, now + 1000L)
        assertTrue(dup is QueueEvaluationOutcome.DuplicateSuppressed)

        // Negation must resolve to CLOSED
        val negated = engine.evaluate(
            openPayload.copy(messageId = "msg-2", content = "Queue is NOT open", componentUrls = emptyList()),
            now + 2000L
        )
        assertTrue(negated is QueueEvaluationOutcome.Accepted)
        assertEquals(QueueStatus.CLOSED, (negated as QueueEvaluationOutcome.Accepted).event.status)

        // Disallowed domain filtered
        val badUrl = engine.evaluate(
            openPayload.copy(messageId = "msg-3", componentUrls = listOf("https://phish.bad/login")),
            now + 3000L
        )
        assertTrue(badUrl is QueueEvaluationOutcome.Filtered)
    }

    @Test
    fun autoJoinManagerHandlesForegroundBackgroundDuplicatesAndCooldown() = runTest {
        val store = JabazLocalStore(InMemoryBacking())
        val manager = AutoJoinManager(store)
        val engine = QueueDetectionEngine(testConfig())
        val now = 1_700_000_000_000L

        val evt1 = (engine.evaluate(
            AnnouncementInput(
                guildId = "111111111111111111",
                channelId = "222222222222222222",
                messageId = "msg-10",
                content = "Queue opened https://queue.jabaz.io/1",
                timestampEpochMs = now
            ),
            now
        ) as QueueEvaluationOutcome.Accepted).event

        val settings = AppSettings(
            monitor = testConfig(),
            autoJoin = AutoJoinSettings(
                enabled = true,
                autoOpenUrl = true,
                cooldownSeconds = 30,
                preventDuplicates = true
            )
        )

        var openedCount = 0
        val opener = MobileDestinationOpener { _, inForeground ->
            if (inForeground) {
                openedCount++
                OpenResult.OpenedImmediately
            } else {
                OpenResult.DeferredToNotificationAction
            }
        }

        val a1 = manager.handleQueueEvent(evt1, settings, null, opener, isAppInForeground = true, nowEpochMs = now)
        assertEquals(JoinStatus.OPENED_DESTINATION, a1.status)
        assertEquals(1, openedCount)

        // Duplicate prevented
        val a2 = manager.handleQueueEvent(evt1, settings, null, opener, isAppInForeground = true, nowEpochMs = now + 40_000L)
        assertEquals(JoinStatus.DUPLICATE_PREVENTED, a2.status)
        assertEquals(1, openedCount)

        // Background event produces PENDING notification-deferred state
        val close = engine.evaluate(
            AnnouncementInput(
                guildId = "111111111111111111",
                channelId = "222222222222222222",
                messageId = "msg-11",
                content = "Queue closed",
                timestampEpochMs = now + 41_000L
            ),
            now + 41_000L
        )
        assertTrue(close is QueueEvaluationOutcome.Accepted)

        val evt2 = (engine.evaluate(
            AnnouncementInput(
                guildId = "111111111111111111",
                channelId = "222222222222222222",
                messageId = "msg-12",
                content = "Queue open https://queue.jabaz.io/2",
                timestampEpochMs = now + 50_000L
            ),
            now + 50_000L
        ) as QueueEvaluationOutcome.Accepted).event

        val bg = manager.handleQueueEvent(evt2, settings, null, opener, isAppInForeground = false, nowEpochMs = now + 50_000L)
        assertEquals(JoinStatus.PENDING, bg.status)
        assertEquals(1, openedCount)
    }

    @Test
    fun reconnectBackoffRespectsBounds() {
        assertEquals(1000L, QueueDetectionEngine.computeReconnectBackoffMs(0, 1000L, 30000L))
        assertEquals(4000L, QueueDetectionEngine.computeReconnectBackoffMs(2, 1000L, 30000L))
        assertEquals(30000L, QueueDetectionEngine.computeReconnectBackoffMs(9, 1000L, 30000L))
    }
}
