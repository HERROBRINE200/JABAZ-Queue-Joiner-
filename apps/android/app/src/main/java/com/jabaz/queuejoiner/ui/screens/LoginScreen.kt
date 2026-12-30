package com.jabaz.queuejoiner.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.ui.unit.dp
import com.jabaz.queuejoiner.shared.models.AuthSessionSummary
import com.jabaz.queuejoiner.shared.models.JabazConstants
import com.jabaz.queuejoiner.ui.components.GlassCard
import com.jabaz.queuejoiner.ui.components.JabazBackdrop
import com.jabaz.queuejoiner.ui.components.JabazEmblem
import com.jabaz.queuejoiner.ui.theme.JabazColors

@Composable
fun LoginScreen(
    initialClientId: String,
    auth: AuthSessionSummary,
    onLoginClick: (String) -> Unit,
    onContinueToDashboard: () -> Unit
) {
    var clientId by remember(initialClientId) { mutableStateOf(initialClientId) }

    JabazBackdrop(modifier = Modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            Spacer(modifier = Modifier.height(16.dp))
            JabazEmblem(size = 64.dp)
            Text("Connect Discord", style = MaterialTheme.typography.headlineMedium, color = JabazColors.TextPrimary)
            Text(
                "OAuth2 PKCE authentication via Chrome Custom Tabs. No passwords or user tokens ever stored.",
                style = MaterialTheme.typography.bodyMedium,
                color = JabazColors.TextSecondary
            )

            GlassCard(borderColor = JabazColors.CyanBorder) {
                Text("Discord Application Client ID", style = MaterialTheme.typography.titleMedium)
                OutlinedTextField(
                    value = clientId,
                    onValueChange = { clientId = it },
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true,
                    placeholder = { Text("17-20 digit Snowflake ID") }
                )
                Text(
                    "Redirect URI registered in Discord Portal:\n${JabazConstants.DEFAULT_ANDROID_REDIRECT_URI}",
                    style = MaterialTheme.typography.labelMedium,
                    color = JabazColors.ElectricCyan
                )
                if (!auth.lastError.isNullOrBlank()) {
                    Text(
                        text = auth.lastError!!,
                        style = MaterialTheme.typography.bodySmall,
                        color = JabazColors.StatusDanger
                    )
                }
                Button(
                    onClick = { onLoginClick(clientId) },
                    enabled = clientId.isNotBlank(),
                    modifier = Modifier.fillMaxWidth(),
                    colors = ButtonDefaults.buttonColors(containerColor = JabazColors.NeonPurple)
                ) {
                    Text("Login with Discord (PKCE)")
                }
            }

            OutlinedButton(
                onClick = onContinueToDashboard,
                modifier = Modifier.fillMaxWidth()
            ) {
                Text("Open Dashboard (Configure Relay First)")
            }
        }
    }
}
