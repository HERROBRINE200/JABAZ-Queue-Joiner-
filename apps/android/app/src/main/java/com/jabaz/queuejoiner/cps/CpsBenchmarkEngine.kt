package com.jabaz.queuejoiner.cps

import com.jabaz.queuejoiner.shared.models.CpsBenchmarkConfig
import com.jabaz.queuejoiner.shared.models.CpsBenchmarkMode
import com.jabaz.queuejoiner.shared.models.CpsBenchmarkStats
import com.jabaz.queuejoiner.shared.models.JabazConstants
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlin.math.abs

/**
 * Isolated local CPS benchmark module.
 * Physically decoupled from Discord OAuth, queue monitoring, and auto-join pipelines.
 */
class CpsBenchmarkEngine {
    private var activeConfig = CpsBenchmarkConfig()
    private var startedAtNs: Long = 0L
    private var running: Boolean = false
    private val timestampsNs = ArrayList<Long>(4096)
    private val window1sNs = ArrayDeque<Long>()
    private val samplesCps = ArrayList<Double>()
    private var peakCps: Double = 0.0
    private var lastSecBucket: Long = 0L
    private var eventsInSec: Long = 0L
    private var syntheticJob: Job? = null

    @Synchronized
    fun start(config: CpsBenchmarkConfig): CpsBenchmarkStats {
        require(config.targetCps in JabazConstants.MIN_CPS_TARGET..JabazConstants.MAX_CPS_TARGET) {
            "CPS target must be between ${JabazConstants.MIN_CPS_TARGET} and ${JabazConstants.MAX_CPS_TARGET}"
        }
        syntheticJob?.cancel()
        syntheticJob = null

        activeConfig = config.copy(
            targetCps = config.targetCps.coerceIn(JabazConstants.MIN_CPS_TARGET, JabazConstants.MAX_CPS_TARGET),
            durationSecs = config.durationSecs.coerceIn(1, 120)
        )
        startedAtNs = System.nanoTime()
        running = true
        timestampsNs.clear()
        window1sNs.clear()
        samplesCps.clear()
        peakCps = 0.0
        lastSecBucket = 0L
        eventsInSec = 0L
        return snapshotLocked(startedAtNs)
    }

    fun startSynthetic(
        scope: CoroutineScope,
        config: CpsBenchmarkConfig,
        onUpdate: (CpsBenchmarkStats) -> Unit
    ): CpsBenchmarkStats {
        val initial = start(config.copy(mode = CpsBenchmarkMode.SYNTHETIC_TIMER))
        val target = initial.targetCps
        val intervalNs = 1_000_000_000L / target.toLong()
        val endNs = startedAtNs + initial.let { activeConfig.durationSecs * 1_000_000_000L }

        syntheticJob = scope.launch(Dispatchers.Default) {
            var nextTick = System.nanoTime()
            var lastUiPush = 0L
            while (isActive && running) {
                val now = System.nanoTime()
                if (now >= endNs) break
                val st = recordAt(now)
                if (now - lastUiPush >= 120_000_000L) {
                    lastUiPush = now
                    onUpdate(st)
                }
                nextTick += intervalNs
                val remNs = nextTick - System.nanoTime()
                if (remNs > 1_500_000L) {
                    delay(remNs / 1_000_000L)
                }
            }
            onUpdate(stop())
        }
        return initial
    }

    @Synchronized
    fun recordManualTap(nowNs: Long = System.nanoTime()): CpsBenchmarkStats {
        return recordAt(nowNs)
    }

    @Synchronized
    fun recordAt(nowNs: Long): CpsBenchmarkStats {
        if (!running) return snapshotLocked(nowNs)
        val maxDurationNs = activeConfig.durationSecs * 1_000_000_000L
        if ((nowNs - startedAtNs) >= maxDurationNs) {
            running = false
            return snapshotLocked(nowNs)
        }

        timestampsNs.add(nowNs)
        window1sNs.addLast(nowNs)
        while (window1sNs.isNotEmpty() && (nowNs - window1sNs.first()) > 1_000_000_000L) {
            window1sNs.removeFirst()
        }
        val cur = window1sNs.size.toDouble()
        if (cur > peakCps) peakCps = cur

        val secBucket = (nowNs - startedAtNs) / 1_000_000_000L
        if (secBucket > lastSecBucket) {
            samplesCps.add(eventsInSec.toDouble())
            lastSecBucket = secBucket
            eventsInSec = 1L
        } else {
            eventsInSec += 1L
        }

        return snapshotLocked(nowNs)
    }

    @Synchronized
    fun stop(): CpsBenchmarkStats {
        syntheticJob?.cancel()
        syntheticJob = null
        running = false
        if (eventsInSec > 0L) {
            samplesCps.add(eventsInSec.toDouble())
            eventsInSec = 0L
        }
        return snapshotLocked(System.nanoTime())
    }

    @Synchronized
    fun stats(nowNs: Long = System.nanoTime()): CpsBenchmarkStats {
        if (running && (nowNs - startedAtNs) >= activeConfig.durationSecs * 1_000_000_000L) {
            running = false
        }
        return snapshotLocked(nowNs)
    }

    private fun snapshotLocked(nowNs: Long): CpsBenchmarkStats {
        val elapsedNs = (nowNs - startedAtNs).coerceAtLeast(0L)
        val elapsedMs = elapsedNs / 1_000_000L
        val elapsedSecs = (elapsedNs / 1_000_000_000.0).coerceAtLeast(0.001)
        val total = timestampsNs.size.toLong()
        val avgCps = if (startedAtNs == 0L) 0.0 else total / elapsedSecs
        val curCps = if (running) {
            window1sNs.count { (nowNs - it) <= 1_000_000_000L }.toDouble()
        } else 0.0

        val intervalsMs = if (timestampsNs.size >= 2) {
            (1 until timestampsNs.size).map { i ->
                (timestampsNs[i] - timestampsNs[i - 1]) / 1_000_000.0
            }
        } else emptyList()

        val meanInterval = if (intervalsMs.isEmpty()) 0.0 else intervalsMs.average()
        val p95Jitter = if (intervalsMs.isEmpty()) 0.0 else {
            val jitters = intervalsMs.map { abs(it - meanInterval) }.sorted()
            val idx = (jitters.size * 0.95).toInt().coerceIn(0, jitters.lastIndex)
            jitters[idx]
        }
        val stability = if (meanInterval <= 1e-6) 100.0 else {
            (100.0 * (1.0 - (p95Jitter / meanInterval))).coerceIn(0.0, 100.0)
        }

        return CpsBenchmarkStats(
            mode = activeConfig.mode,
            targetCps = activeConfig.targetCps,
            elapsedMs = elapsedMs,
            totalEvents = total,
            currentCps = curCps,
            averageCps = avgCps,
            peakCps = peakCps,
            meanIntervalMs = meanInterval,
            p95JitterMs = p95Jitter,
            stabilityPercent = stability,
            running = running,
            samplesCps = samplesCps.toList()
        )
    }
}
