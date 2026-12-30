package com.jabaz.queuejoiner.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import coil.compose.AsyncImage
import com.jabaz.queuejoiner.shared.models.AuthConnectionState
import com.jabaz.queuejoiner.shared.models.DashboardSnapshot
import com.jabaz.queuejoiner.shared.models.MonitorConnectionState
import com.jabaz.queuejoiner.shared.models.QueueEvent
import com.jabaz.queuejoiner.shared.models.QueueStatus
import com.jabaz.queuejoiner.ui.components.GlassCard
import com.jabaz.queuejoiner.ui.components.StatusBadge
import com.jabaz.queuejoiner.ui.theme.JabazColors
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

@Composable
fun DashboardScreen(
    snapshot: DashboardSnapshot,
    onToggleMonitor: () -> Unit,
    onOpenQueueEvent: (QueueEvent) -> Unit,
    onNavigateAutoJoin: () -> Unit,
    onNavigateNotifications: () -> Unit,
    onNavigateActivity: () -> Unit,
    onNavigateAccount: () -> Unit
) {
    val isMonitoring = snapshot.monitorState in setOf(
        MonitorConnectionState.ACTIVE,
        MonitorConnectionState.CONNECTING,
        MonitorConnectionState.RECONNECTING
    )

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        // Discord Connection Card
        item {
            GlassCard {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        if (snapshot.auth.user != null) {
                            AsyncImage(
                                model = snapshot.auth.user!!.avatarUrl,
                                contentDescription = "Discord Avatar",
                                modifier = Modifier.size(44.dp).clip(RoundedCornerShape(12.dp))
                            )
                        }
                        Column {
                            Text("Discord Connection", style = MaterialTheme.typography.labelMedium, color = JabazColors.TextMuted)
                            Text(
                                text = snapshot.auth.user?.let { it.globalName ?: "@${it.username}" } ?: "Not Connected",
                                style = MaterialTheme.typography.titleMedium,
                                color = JabazColors.TextPrimary
                            )
                        }
                    }
                    StatusBadge(
                        label = snapshot.auth.state.name,
                        color = when (snapshot.auth.state) {
                            AuthConnectionState.CONNECTED -> JabazColors.StatusOpen
                            AuthConnectionState.EXPIRING_SOON -> JabazColors.StatusWarn
                            AuthConnectionState.EXPIRED, AuthConnectionState.ERROR -> JabazColors.StatusDanger
                            else -> JabazColors.TextMuted
                        }
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    OutlinedButton(onClick = onNavigateAccount, modifier = Modifier.weight(1f)) {
                        Text("Account")
                    }
                    OutlinedButton(onClick = onNavigateNotifications, modifier = Modifier.weight(1f)) {
                        Text("Alerts")
                    }
                }
            }
        }

        // Monitoring Status, Queue Status & Uptime
        item {
            GlassCard(borderColor = JabazColors.CyanBorder) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column {
                        Text("Queue Status", style = MaterialTheme.typography.labelMedium, color = JabazColors.TextMuted)
                        Text(
                            text = snapshot.queueStatus.name,
                            style = MaterialTheme.typography.headlineMedium,
                            color = if (snapshot.queueStatus == QueueStatus.OPEN) JabazColors.StatusOpen else JabazColors.TextPrimary
                        )
                    }
                    Column(horizontalAlignment = Alignment.End) {
                        StatusBadge(
                            label = snapshot.monitorState.name,
                            color = when (snapshot.monitorState) {
                                MonitorConnectionState.ACTIVE -> JabazColors.ElectricCyan
                                MonitorConnectionState.RECONNECTING, MonitorConnectionState.CONNECTING -> JabazColors.StatusWarn
                                MonitorConnectionState.ERROR -> JabazColors.StatusDanger
                                else -> JabazColors.TextMuted
                            }
                        )
                        Text(
                            text = "Uptime ${formatUptime(snapshot.monitoringUptimeSecs)}",
                            style = MaterialTheme.typography.labelMedium,
                            color = JabazColors.TextSecondary,
                            modifier = Modifier.padding(top = 6.dp)
                        )
                    }
                }

                Button(
                    onClick = onToggleMonitor,
                    modifier = Modifier.fillMaxWidth(),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = if (isMonitoring) JabazColors.StatusDanger else JabazColors.NeonPurple
                    )
                ) {
                    Text(if (isMonitoring) "Stop Queue Monitor" else "Start Queue Monitor")
                }
            }
        }

        // Last Queue Event
        item {
            GlassCard {
                Text("Last Queue Event", style = MaterialTheme.typography.titleMedium)
                val evt = snapshot.lastQueueEvent
                if (evt == null) {
                    Text("No queue events detected yet.", color = JabazColors.TextMuted)
                } else {
                    Text(evt.title, fontWeight = FontWeight.SemiBold, color = JabazColors.TextPrimary)
                    Text(evt.rawExcerpt, style = MaterialTheme.typography.bodySmall, color = JabazColors.TextSecondary)
                    if (!evt.destinationUrl.isNullOrBlank()) {
                        Text(evt.destinationUrl!!, style = MaterialTheme.typography.labelMedium, color = JabazColors.ElectricCyan)
                        Button(
                            onClick = { onOpenQueueEvent(evt) },
                            colors = ButtonDefaults.buttonColors(containerColor = JabazColors.DeepCyan)
                        ) {
                            Text("Open Official Queue")
                        }
                    }
                }
            }
        }

        // Last Join Result & Auto-Join Configuration
        item {
            GlassCard {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text("Last Join Result", style = MaterialTheme.typography.titleMedium)
                    val att = snapshot.lastJoinAttempt
                    if (att != null) {
                        StatusBadge(
                            label = att.status.name.replace('_', ' '),
                            color = JabazColors.ElectricCyan
                        )
                    }
                }
                Text(
                    text = snapshot.lastJoinAttempt?.message ?: "No join actions executed yet.",
                    color = JabazColors.TextSecondary
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(
                        text = "Auto-Join: ${if (snapshot.autoJoin.enabled) "ON" else "OFF"} · Cooldown ${snapshot.autoJoin.cooldownSeconds}s",
                        style = MaterialTheme.typography.labelMedium,
                        color = JabazColors.SoftPurple
                    )
                    OutlinedButton(onClick = onNavigateAutoJoin) {
                        Text("Configure")
                    }
                }
            }
        }

        // Recent Activity
        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text("Recent Activity", style = MaterialTheme.typography.titleMedium, color = JabazColors.TextPrimary)
                OutlinedButton(onClick = onNavigateActivity) {
                    Text("View All")
                }
            }
        }

        items(snapshot.recentActivity.take(5), key = { it.id }) { entry ->
            GlassCard {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Text(entry.title, fontWeight = FontWeight.SemiBold, color = JabazColors.TextPrimary)
                    Text(formatClock(entry.timestampEpochMs), style = MaterialTheme.typography.labelMedium, color = JabazColors.TextMuted)
                }
                Text(entry.detail, style = MaterialTheme.typography.bodySmall, color = JabazColors.TextSecondary)
            }
        }
    }
}

private fun formatUptime(secs: Long): String {
    val h = secs / 3600
    val m = (secs % 3600) / 60
    val s = secs % 60
    return "%02d:%02d:%02d".format(h, m, s)
}

private fun formatClock(epochMs: Long): String =
    SimpleDateFormat("HH:mm:ss", Locale.getDefault()).format(Date(epochMs))
