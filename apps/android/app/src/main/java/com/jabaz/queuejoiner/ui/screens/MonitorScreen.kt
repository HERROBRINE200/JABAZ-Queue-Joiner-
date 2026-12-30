package com.jabaz.queuejoiner.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.jabaz.queuejoiner.shared.models.AppSettings
import com.jabaz.queuejoiner.shared.models.DiagnosticCheck
import com.jabaz.queuejoiner.shared.models.MonitorConnectionState
import com.jabaz.queuejoiner.shared.models.QueueEvent
import com.jabaz.queuejoiner.ui.components.GlassCard
import com.jabaz.queuejoiner.ui.components.SettingToggleRow
import com.jabaz.queuejoiner.ui.components.StatusBadge
import com.jabaz.queuejoiner.ui.theme.JabazColors

@Composable
fun MonitorScreen(
    settings: AppSettings,
    monitorState: MonitorConnectionState,
    hasRelayKey: Boolean,
    queueEvents: List<QueueEvent>,
    diagnostics: List<DiagnosticCheck>,
    onSaveMonitorConfig: (AppSettings, String?) -> Unit,
    onStartMonitor: () -> Unit,
    onStopMonitor: () -> Unit,
    onRunDiagnostics: () -> Unit,
    onOpenQueueEvent: (QueueEvent) -> Unit
) {
    var relayUrl by remember(settings.monitor.relayBaseUrl) { mutableStateOf(settings.monitor.relayBaseUrl) }
    var guildId by remember(settings.monitor.guildId) { mutableStateOf(settings.monitor.guildId) }
    var channelId by remember(settings.monitor.channelId) { mutableStateOf(settings.monitor.channelId) }
    var allowedDomains by remember(settings.monitor.allowedDomains) {
        mutableStateOf(settings.monitor.allowedDomains.joinToString(", "))
    }
    var relayApiKey by remember { mutableStateOf("") }
    var fgServiceEnabled by remember(settings.foregroundServiceEnabled) {
        mutableStateOf(settings.foregroundServiceEnabled)
    }

    val isActive = monitorState in setOf(
        MonitorConnectionState.ACTIVE,
        MonitorConnectionState.CONNECTING,
        MonitorConnectionState.RECONNECTING
    )

    LazyColumn(
        modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        item {
            GlassCard(borderColor = JabazColors.CyanBorder) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text("Authorized Bot Relay Monitor", style = MaterialTheme.typography.titleMedium)
                    StatusBadge(
                        label = monitorState.name,
                        color = if (isActive) JabazColors.ElectricCyan else JabazColors.TextMuted
                    )
                }
                Text(
                    "Normal OAuth2 login does not read Discord guild messages. Android connects battery-efficiently to your authorized JABAZ Bot Relay.",
                    style = MaterialTheme.typography.bodySmall,
                    color = JabazColors.TextSecondary
                )
                OutlinedTextField(
                    value = relayUrl,
                    onValueChange = { relayUrl = it },
                    label = { Text("Bot Relay Base URL (HTTPS)") },
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true
                )
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    OutlinedTextField(
                        value = guildId,
                        onValueChange = { guildId = it },
                        label = { Text("Guild ID") },
                        modifier = Modifier.weight(1f),
                        singleLine = true
                    )
                    OutlinedTextField(
                        value = channelId,
                        onValueChange = { channelId = it },
                        label = { Text("Channel ID") },
                        modifier = Modifier.weight(1f),
                        singleLine = true
                    )
                }
                OutlinedTextField(
                    value = allowedDomains,
                    onValueChange = { allowedDomains = it },
                    label = { Text("Allowed Official Domains") },
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true
                )
                OutlinedTextField(
                    value = relayApiKey,
                    onValueChange = { relayApiKey = it },
                    label = {
                        Text(if (hasRelayKey) "Relay API Key (Encrypted)" else "Relay API Key (Optional)")
                    },
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true
                )

                SettingToggleRow(
                    title = "User-Enabled Foreground Service",
                    subtitle = "Keeps live WebSocket monitoring open with ongoing status notification. When off, uses battery-saving WorkManager (>=15m).",
                    checked = fgServiceEnabled,
                    onCheckedChange = { fgServiceEnabled = it }
                )

                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    OutlinedButton(
                        onClick = {
                            val updated = settings.copy(
                                foregroundServiceEnabled = fgServiceEnabled,
                                monitor = settings.monitor.copy(
                                    relayBaseUrl = relayUrl.trim(),
                                    guildId = guildId.trim(),
                                    channelId = channelId.trim(),
                                    allowedDomains = allowedDomains.split(",").map { it.trim() }.filter { it.isNotEmpty() }
                                )
                            )
                            onSaveMonitorConfig(updated, relayApiKey.takeIf { it.isNotBlank() })
                            relayApiKey = ""
                        },
                        modifier = Modifier.weight(1f)
                    ) {
                        Text("Save Config")
                    }
                    Button(
                        onClick = { if (isActive) onStopMonitor() else onStartMonitor() },
                        modifier = Modifier.weight(1f),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = if (isActive) JabazColors.StatusDanger else JabazColors.NeonPurple
                        )
                    ) {
                        Text(if (isActive) "Stop" else "Start")
                    }
                }
            }
        }

        item {
            GlassCard {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text("Connection Diagnostics", style = MaterialTheme.typography.titleMedium)
                    OutlinedButton(onClick = onRunDiagnostics) {
                        Text("Run Probes")
                    }
                }
                diagnostics.forEach { chk ->
                    Column(modifier = Modifier.padding(vertical = 4.dp)) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween
                        ) {
                            Text(chk.name, color = JabazColors.TextPrimary)
                            Text(
                                "${chk.status.name}${chk.latencyMs?.let { " · ${it}ms" } ?: ""}",
                                style = MaterialTheme.typography.labelMedium,
                                color = JabazColors.ElectricCyan
                            )
                        }
                        Text(chk.summary, style = MaterialTheme.typography.bodySmall, color = JabazColors.TextSecondary)
                    }
                }
            }
        }

        item {
            Text("Detected Queue Announcements", style = MaterialTheme.typography.titleMedium, color = JabazColors.TextPrimary)
        }

        items(queueEvents.take(25), key = { it.eventId }) { evt ->
            GlassCard {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Text(evt.title, color = JabazColors.TextPrimary)
                    StatusBadge(evt.status.name, JabazColors.ElectricCyan)
                }
                Text(evt.rawExcerpt, style = MaterialTheme.typography.bodySmall, color = JabazColors.TextSecondary)
                if (!evt.destinationUrl.isNullOrBlank()) {
                    Button(onClick = { onOpenQueueEvent(evt) }) {
                        Text("Open Official URL")
                    }
                }
            }
        }
    }
}
