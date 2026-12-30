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
import androidx.compose.material3.OutlinedTextField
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
fun AutoJoinSettingsScreen(
    settings: AppSettings,
    hasOperatorToken: Boolean,
    onSave: (AppSettings, String?) -> Unit
) {
    var form by remember(settings.autoJoin) { mutableStateOf(settings.autoJoin) }
    var cooldownText by remember(settings.autoJoin.cooldownSeconds) {
        mutableStateOf(settings.autoJoin.cooldownSeconds.toString())
    }
    var opToken by remember { mutableStateOf("") }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        GlassCard(borderColor = JabazColors.CyanBorder) {
            Text("Compliant Automatic Join Policy", style = MaterialTheme.typography.titleMedium)
            Text(
                "When foregrounded, opens the official HTTPS queue URL via Chrome Custom Tabs. When backgrounded, posts a high-priority heads-up alert with one-tap launch per Android OS restrictions.",
                style = MaterialTheme.typography.bodySmall,
                color = JabazColors.TextSecondary
            )

            SettingToggleRow(
                title = "Enable Auto-Join Workflow",
                checked = form.enabled,
                onCheckedChange = { form = form.copy(enabled = it) }
            )
            SettingToggleRow(
                title = "Auto-Open Official URL",
                checked = form.autoOpenUrl,
                onCheckedChange = { form = form.copy(autoOpenUrl = it) }
            )
            SettingToggleRow(
                title = "Duplicate Request Protection",
                checked = form.preventDuplicates,
                onCheckedChange = { form = form.copy(preventDuplicates = it) }
            )
            SettingToggleRow(
                title = "Enforce Domain Allowlist",
                checked = form.requireDomainAllowlist,
                onCheckedChange = { form = form.copy(requireDomainAllowlist = it) }
            )
            SettingToggleRow(
                title = "Respect Operator & Discord Rate Limits",
                checked = form.respectRateLimits,
                onCheckedChange = { form = form.copy(respectRateLimits = it) }
            )

            OutlinedTextField(
                value = cooldownText,
                onValueChange = { cooldownText = it },
                label = { Text("Cooldown Window (seconds, 1..3600)") },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true
            )
        }

        GlassCard {
            Text("Documented Operator API (Optional)", style = MaterialTheme.typography.titleMedium)
            SettingToggleRow(
                title = "Use Official Operator API",
                checked = form.useOperatorApi,
                onCheckedChange = { form = form.copy(useOperatorApi = it) }
            )
            OutlinedTextField(
                value = form.operatorApiUrl.orEmpty(),
                onValueChange = {
                    form = form.copy(operatorApiUrl = it.trim().ifEmpty { null })
                },
                label = { Text("Operator API URL (HTTPS)") },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true
            )
            OutlinedTextField(
                value = opToken,
                onValueChange = { opToken = it },
                label = {
                    Text(if (hasOperatorToken) "Operator Token (Encrypted)" else "Operator Bearer Token")
                },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true
            )
            Button(
                onClick = {
                    val cooldown = (cooldownText.toIntOrNull() ?: 15).coerceIn(1, 3600)
                    onSave(
                        settings.copy(autoJoin = form.copy(cooldownSeconds = cooldown)),
                        opToken.takeIf { it.isNotBlank() }
                    )
                    opToken = ""
                },
                modifier = Modifier.fillMaxWidth(),
                colors = ButtonDefaults.buttonColors(containerColor = JabazColors.NeonPurple)
            ) {
                Text("Save Auto-Join Settings")
            }
        }
    }
}
