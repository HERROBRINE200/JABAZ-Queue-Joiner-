package com.jabaz.queuejoiner.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.jabaz.queuejoiner.shared.models.AppSettings
import com.jabaz.queuejoiner.ui.components.GlassCard
import com.jabaz.queuejoiner.ui.components.SettingToggleRow
import com.jabaz.queuejoiner.ui.theme.JabazColors

@Composable
fun NotificationSettingsScreen(
    settings: AppSettings,
    hasPermission: Boolean,
    onRequestPermission: () -> Unit,
    onSendTestNotification: () -> Unit,
    onSave: (AppSettings) -> Unit
) {
    var notif by remember(settings.notifications) { mutableStateOf(settings.notifications) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        GlassCard(borderColor = JabazColors.CyanBorder) {
            Text("Android Native Notifications", style = MaterialTheme.typography.titleMedium)
            Text(
                if (hasPermission) "POST_NOTIFICATIONS permission granted."
                else "Notification permission required on Android 13+ for heads-up alerts.",
                style = MaterialTheme.typography.bodySmall,
                color = if (hasPermission) JabazColors.StatusOpen else JabazColors.StatusWarn
            )
            if (!hasPermission) {
                OutlinedButton(onClick = onRequestPermission, modifier = Modifier.fillMaxWidth()) {
                    Text("Grant Notification Permission")
                }
            }
            OutlinedButton(onClick = onSendTestNotification, modifier = Modifier.fillMaxWidth()) {
                Text("Send Test Queue Alert")
            }
        }

        GlassCard {
            SettingToggleRow(
                title = "Enable All Notifications",
                checked = notif.enabled,
                onCheckedChange = { notif = notif.copy(enabled = it) }
            )
            SettingToggleRow(
                title = "Queue Open Alerts",
                subtitle = "High-priority heads-up banner with official launch action",
                checked = notif.notifyOnQueueOpen,
                onCheckedChange = { notif = notif.copy(notifyOnQueueOpen = it) }
            )
            SettingToggleRow(
                title = "Queue Close Alerts",
                checked = notif.notifyOnQueueClose,
                onCheckedChange = { notif = notif.copy(notifyOnQueueClose = it) }
            )
            SettingToggleRow(
                title = "Join Result Alerts",
                checked = notif.notifyOnJoinResult,
                onCheckedChange = { notif = notif.copy(notifyOnJoinResult = it) }
            )
            SettingToggleRow(
                title = "Connection Drop Alerts",
                checked = notif.notifyOnConnectionDrop,
                onCheckedChange = { notif = notif.copy(notifyOnConnectionDrop = it) }
            )
            SettingToggleRow(
                title = "Sound & Vibration",
                checked = notif.soundEnabled,
                onCheckedChange = { notif = notif.copy(soundEnabled = it) }
            )

            Button(
                onClick = { onSave(settings.copy(notifications = notif)) },
                modifier = Modifier.fillMaxWidth(),
                colors = ButtonDefaults.buttonColors(containerColor = JabazColors.NeonPurple)
            ) {
                Text("Save Notification Preferences")
            }
        }
    }
}
