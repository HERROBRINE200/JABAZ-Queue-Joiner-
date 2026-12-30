package com.jabaz.queuejoiner.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.jabaz.queuejoiner.shared.models.CpsBenchmarkMode
import com.jabaz.queuejoiner.shared.models.CpsBenchmarkStats
import com.jabaz.queuejoiner.shared.models.JabazConstants
import com.jabaz.queuejoiner.ui.components.GlassCard
import com.jabaz.queuejoiner.ui.components.StatusBadge
import com.jabaz.queuejoiner.ui.theme.JabazColors

@Composable
fun CpsBenchmarkScreen(
    initialTargetCps: Int,
    stats: CpsBenchmarkStats,
    onSaveTarget: (Int) -> Unit,
    onStart: (Int, Int, CpsBenchmarkMode) -> Unit,
    onTapPad: () -> Unit,
    onStop: () -> Unit
) {
    var targetCps by remember(initialTargetCps) {
        mutableIntStateOf(initialTargetCps.coerceIn(JabazConstants.MIN_CPS_TARGET, JabazConstants.MAX_CPS_TARGET))
    }
    var durationSecs by remember { mutableIntStateOf(10) }
    var mode by remember { mutableStateOf(CpsBenchmarkMode.MANUAL_INPUT) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        GlassCard(borderColor = JabazColors.GlassBorder) {
            Text("Isolated Local CPS Module", style = MaterialTheme.typography.titleMedium)
            Text(
                "Physically isolated from Discord and Queue interactions. Measures local touch cadence or synthetic local timer precision (1–1000 CPS).",
                style = MaterialTheme.typography.bodySmall,
                color = JabazColors.TextSecondary
            )

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text("Target CPS", style = MaterialTheme.typography.bodyMedium)
                StatusBadge("$targetCps CPS", JabazColors.ElectricCyan)
            }

            Slider(
                value = targetCps.toFloat(),
                onValueChange = {
                    targetCps = it.toInt().coerceIn(JabazConstants.MIN_CPS_TARGET, JabazConstants.MAX_CPS_TARGET)
                },
                onValueChangeFinished = { onSaveTarget(targetCps) },
                valueRange = 1f..1000f,
                colors = SliderDefaults.colors(
                    thumbColor = JabazColors.ElectricCyan,
                    activeTrackColor = JabazColors.NeonPurple
                )
            )

            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(
                    selected = mode == CpsBenchmarkMode.MANUAL_INPUT,
                    onClick = { if (!stats.running) mode = CpsBenchmarkMode.MANUAL_INPUT },
                    label = { Text("Manual Touch") }
                )
                FilterChip(
                    selected = mode == CpsBenchmarkMode.SYNTHETIC_TIMER,
                    onClick = { if (!stats.running) mode = CpsBenchmarkMode.SYNTHETIC_TIMER },
                    label = { Text("Synthetic Timer") }
                )
            }

            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(5, 10, 30).forEach { sec ->
                    FilterChip(
                        selected = durationSecs == sec,
                        onClick = { if (!stats.running) durationSecs = sec },
                        label = { Text("${sec}s") }
                    )
                }
            }

            Button(
                onClick = {
                    if (stats.running) onStop() else onStart(targetCps, durationSecs, mode)
                },
                modifier = Modifier.fillMaxWidth(),
                colors = ButtonDefaults.buttonColors(
                    containerColor = if (stats.running) JabazColors.StatusDanger else JabazColors.NeonPurple
                )
            ) {
                Text(if (stats.running) "Stop Test" else "Start Benchmark")
            }
        }

        // Interactive Touch Surface
        Surface(
            modifier = Modifier
                .fillMaxWidth()
                .height(150.dp)
                .clickable(enabled = stats.running && mode == CpsBenchmarkMode.MANUAL_INPUT) {
                    onTapPad()
                },
            shape = RoundedCornerShape(18.dp),
            color = JabazColors.GlassElevated,
            border = BorderStroke(1.5.dp, if (stats.running) JabazColors.ElectricCyan else JabazColors.GlassBorder)
        ) {
            Box(contentAlignment = Alignment.Center) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(
                        text = "%.1f CPS".format(stats.currentCps),
                        style = MaterialTheme.typography.headlineMedium,
                        color = JabazColors.ElectricCyan
                    )
                    Text(
                        text = when {
                            !stats.running -> "Press Start Benchmark above"
                            mode == CpsBenchmarkMode.MANUAL_INPUT -> "Tap rapidly here!"
                            else -> "Synthetic timer targeting $targetCps CPS"
                        },
                        style = MaterialTheme.typography.bodySmall,
                        color = JabazColors.TextSecondary
                    )
                }
            }
        }

        // Statistics Card
        GlassCard {
            Text("Benchmark Telemetry", style = MaterialTheme.typography.titleMedium)
            StatRow("Average CPS", "%.2f".format(stats.averageCps))
            StatRow("Peak 1s CPS", "%.1f".format(stats.peakCps))
            StatRow("Total Events", "${stats.totalEvents}")
            StatRow("Mean Interval", "%.2f ms".format(stats.meanIntervalMs))
            StatRow("P95 Jitter", "±%.2f ms".format(stats.p95JitterMs))
            StatRow("Stability Score", "%.1f%%".format(stats.stabilityPercent))
        }
    }
}

@Composable
private fun StatRow(label: String, value: String) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Text(label, color = JabazColors.TextMuted)
        Text(value, style = MaterialTheme.typography.labelMedium, color = JabazColors.TextPrimary)
    }
}
