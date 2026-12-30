package com.jabaz.queuejoiner.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import coil.compose.AsyncImage
import com.jabaz.queuejoiner.shared.models.AppSettings
import com.jabaz.queuejoiner.shared.models.AuthSessionSummary
import com.jabaz.queuejoiner.shared.models.JabazConstants
import com.jabaz.queuejoiner.ui.components.GlassCard
import com.jabaz.queuejoiner.ui.components.SettingToggleRow
import com.jabaz.queuejoiner.ui.components.StatusBadge
import com.jabaz.queuejoiner.ui.theme.JabazColors
import java.text.DateFormat
import java.util.Date

@Composable
fun AccountSettingsScreen(
    auth: AuthSessionSummary,
    settings: AppSettings,
    vaultBackend: String,
    syncRevision: Long,
    onLoginOrReconnect: (String) -> Unit,
    onRefreshSession: () -> Unit,
    onLogout: () -> Unit,
    onSaveSettings: (AppSettings) -> Unit,
    onSyncNow: () -> Unit,
    onClearVault: () -> Unit,
    onOpenNotificationSettings: () -> Unit
) {
    var clientId by remember(settings.discordClientId) { mutableStateOf(settings.discordClientId) }
    var pollMinutes by remember(settings.batterySaverPollingMinutes) {
        mutableStateOf(settings.batterySaverPollingMinutes.toString())
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        GlassCard(borderColor = JabazColors.CyanBorder) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text("Discord OAuth2 Account", style = MaterialTheme.typography.titleMedium)
                StatusBadge(auth.state.name, JabazColors.ElectricCyan)
            }
            if (auth.user != null) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    AsyncImage(
                        model = auth.user!!.avatarUrl,
                        contentDescription = "Avatar",
                        modifier = Modifier.size(48.dp).clip(RoundedCornerShape(14.dp))
                    )
                    Column {
                        Text(auth.user!!.globalName ?: auth.user!!.username, color = JabazColors.TextPrimary)
                        Text("@${auth.user!!.username} · ${auth.user!!.id}", style = MaterialTheme.typography.labelMedium, color = JabazColors.TextMuted)
                    }
                }
            }
            auth.expiresAtEpochMs?.let { exp ->
                Text(
                    "Expires: ${DateFormat.getDateTimeInstance().format(Date(exp))}",
                    style = MaterialTheme.typography.bodySmall,
                    color = JabazColors.TextSecondary
                )
            }
            OutlinedTextField(
                value = clientId,
                onValueChange = { clientId = it },
                label = { Text("Discord Client ID") },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true
            )
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Button(
                    onClick = { onLoginOrReconnect(clientId) },
                    enabled = clientId.isNotBlank(),
                    modifier = Modifier.weight(1f),
                    colors = ButtonDefaults.buttonColors(containerColor = JabazColors.NeonPurple)
                ) {
                    Text(if (auth.user == null) "Login" else "Reconnect")
                }
                if (auth.hasRefreshToken) {
                    OutlinedButton(onClick = onRefreshSession, modifier = Modifier.weight(1f)) {
                        Text("Refresh")
                    }
                }
            }
            if (auth.user != null) {
                OutlinedButton(onClick = onLogout, modifier = Modifier.fillMaxWidth()) {
                    Text("Logout & Revoke Token", color = JabazColors.StatusDanger)
                }
            }
        }

        GlassCard {
            Text("Battery, Sync & Encrypted Storage", style = MaterialTheme.typography.titleMedium)
            Text("Vault: $vaultBackend · Sync rev $syncRevision", style = MaterialTheme.typography.labelMedium, color = JabazColors.ElectricCyan)

            SettingToggleRow(
                title = "Cross-Device Relay Sync",
                checked = settings.syncEnabled,
                onCheckedChange = { onSaveSettings(settings.copy(syncEnabled = it)) }
            )

            OutlinedTextField(
                value = pollMinutes,
                onValueChange = { pollMinutes = it },
                label = { Text("WorkManager Background Interval (min >= 15)") },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true
            )

            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedButton(
                    onClick = {
                        val mins = (pollMinutes.toIntOrNull() ?: 15).coerceAtLeast(JabazConstants.MIN_WORKMANAGER_POLL_MINUTES)
                        onSaveSettings(settings.copy(discordClientId = clientId.trim(), batterySaverPollingMinutes = mins))
                    },
                    modifier = Modifier.weight(1f)
                ) {
                    Text("Save Prefs")
                }
                OutlinedButton(onClick = onSyncNow, modifier = Modifier.weight(1f)) {
                    Text("Sync Now")
                }
            }

            OutlinedButton(onClick = onOpenNotificationSettings, modifier = Modifier.fillMaxWidth()) {
                Text("Notification Settings")
            }

            OutlinedButton(onClick = onClearVault, modifier = Modifier.fillMaxWidth()) {
                Text("Clear Encrypted Keystore", color = JabazColors.StatusDanger)
            }
        }
    }
}
