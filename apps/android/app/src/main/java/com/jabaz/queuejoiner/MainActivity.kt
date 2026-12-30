package com.jabaz.queuejoiner

import android.Manifest
import android.content.Intent
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.AccountCircle
import androidx.compose.material.icons.filled.Bolt
import androidx.compose.material.icons.filled.Dashboard
import androidx.compose.material.icons.filled.History
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Radar
import androidx.compose.material.icons.filled.Speed
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.jabaz.queuejoiner.shared.models.MonitorConnectionState
import com.jabaz.queuejoiner.ui.JabazViewModel
import com.jabaz.queuejoiner.ui.components.JabazBackdrop
import com.jabaz.queuejoiner.ui.components.JabazEmblem
import com.jabaz.queuejoiner.ui.screens.AccountSettingsScreen
import com.jabaz.queuejoiner.ui.screens.ActivityHistoryScreen
import com.jabaz.queuejoiner.ui.screens.AutoJoinSettingsScreen
import com.jabaz.queuejoiner.ui.screens.CpsBenchmarkScreen
import com.jabaz.queuejoiner.ui.screens.DashboardScreen
import com.jabaz.queuejoiner.ui.screens.LoginScreen
import com.jabaz.queuejoiner.ui.screens.MonitorScreen
import com.jabaz.queuejoiner.ui.screens.NotificationSettingsScreen
import com.jabaz.queuejoiner.ui.screens.SplashScreen
import com.jabaz.queuejoiner.ui.theme.JabazColors
import com.jabaz.queuejoiner.ui.theme.JabazTheme

sealed class JabazRoute(val title: String) {
    data object Splash : JabazRoute("JABAZ")
    data object Login : JabazRoute("Discord Login")
    data object Dashboard : JabazRoute("Dashboard")
    data object Monitor : JabazRoute("Queue Monitor")
    data object AutoJoin : JabazRoute("Auto-Join Settings")
    data object Cps : JabazRoute("CPS Benchmark")
    data object Notifications : JabazRoute("Notification Settings")
    data object Activity : JabazRoute("Activity History")
    data object Account : JabazRoute("Account Settings")
}

class MainActivity : ComponentActivity() {
    private val viewModel: JabazViewModel by viewModels()

    private val requestNotifPerm =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            viewModel.postBanner(
                if (granted) "Notification permission granted."
                else "Notifications denied; heads-up alerts disabled."
            )
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        handleIncomingIntent(intent)

        setContent {
            JabazTheme {
                JabazAppRoot(
                    viewModel = viewModel,
                    requestNotificationPermission = {
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                            requestNotifPerm.launch(Manifest.permission.POST_NOTIFICATIONS)
                        }
                    },
                    hasNotificationPermission = {
                        (application as JabazApplication).notificationDispatcher.hasNotificationPermission()
                    }
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIncomingIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        viewModel.setForeground(true)
    }

    override fun onPause() {
        viewModel.setForeground(false)
        super.onPause()
    }

    private fun handleIncomingIntent(intent: Intent?) {
        val data = intent?.data ?: return
        if (data.scheme == "jabaz" && data.host == "oauth" && data.path == "/callback") {
            viewModel.handleOAuthCallbackUri(data)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun JabazAppRoot(
    viewModel: JabazViewModel,
    requestNotificationPermission: () -> Unit,
    hasNotificationPermission: () -> Boolean
) {
    val state by viewModel.uiState.collectAsState()
    var route by remember { mutableStateOf<JabazRoute>(JabazRoute.Splash) }
    val snackbarHostState = remember { SnackbarHostState() }

    LaunchedEffect(state.statusBanner) {
        state.statusBanner?.let { msg ->
            snackbarHostState.showSnackbar(msg)
            viewModel.clearBanner()
        }
    }

    when (route) {
        JabazRoute.Splash -> {
            SplashScreen(
                isAuthenticated = state.snapshot.auth.user != null,
                onFinished = { authed ->
                    route = if (authed) JabazRoute.Dashboard else JabazRoute.Login
                }
            )
        }

        JabazRoute.Login -> {
            LoginScreen(
                initialClientId = state.settings.discordClientId,
                auth = state.snapshot.auth,
                onLoginClick = { cid -> viewModel.startDiscordOAuth(cid) },
                onContinueToDashboard = { route = JabazRoute.Dashboard }
            )
        }

        else -> {
            val isSecondaryScreen = route in setOf(
                JabazRoute.AutoJoin,
                JabazRoute.Notifications,
                JabazRoute.Activity
            )

            Scaffold(
                containerColor = JabazColors.Obsidian,
                snackbarHost = { SnackbarHost(snackbarHostState) },
                topBar = {
                    TopAppBar(
                        colors = TopAppBarDefaults.topAppBarColors(
                            containerColor = JabazColors.Obsidian,
                            titleContentColor = JabazColors.TextPrimary
                        ),
                        navigationIcon = {
                            if (isSecondaryScreen) {
                                IconButton(onClick = { route = JabazRoute.Dashboard }) {
                                    Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
                                }
                            }
                        },
                        title = {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                JabazEmblem(size = 28.dp)
                                Spacer(modifier = Modifier.width(10.dp))
                                Text(route.title)
                            }
                        },
                        actions = {
                            IconButton(onClick = { route = JabazRoute.Notifications }) {
                                Icon(Icons.Default.Notifications, contentDescription = "Notifications")
                            }
                            IconButton(onClick = { route = JabazRoute.Activity }) {
                                Icon(Icons.Default.History, contentDescription = "Activity History")
                            }
                        }
                    )
                },
                bottomBar = {
                    NavigationBar(containerColor = JabazColors.DeepViolet) {
                        NavigationBarItem(
                            selected = route == JabazRoute.Dashboard,
                            onClick = { route = JabazRoute.Dashboard },
                            icon = { Icon(Icons.Default.Dashboard, contentDescription = null) },
                            label = { Text("Home") }
                        )
                        NavigationBarItem(
                            selected = route == JabazRoute.Monitor,
                            onClick = { route = JabazRoute.Monitor },
                            icon = { Icon(Icons.Default.Radar, contentDescription = null) },
                            label = { Text("Monitor") }
                        )
                        NavigationBarItem(
                            selected = route == JabazRoute.AutoJoin,
                            onClick = { route = JabazRoute.AutoJoin },
                            icon = { Icon(Icons.Default.Bolt, contentDescription = null) },
                            label = { Text("Join") }
                        )
                        NavigationBarItem(
                            selected = route == JabazRoute.Cps,
                            onClick = { route = JabazRoute.Cps },
                            icon = { Icon(Icons.Default.Speed, contentDescription = null) },
                            label = { Text("CPS") }
                        )
                        NavigationBarItem(
                            selected = route == JabazRoute.Account,
                            onClick = { route = JabazRoute.Account },
                            icon = { Icon(Icons.Default.AccountCircle, contentDescription = null) },
                            label = { Text("Account") }
                        )
                    }
                }
            ) { innerPadding ->
                JabazBackdrop(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(innerPadding)
                ) {
                    Box(modifier = Modifier.fillMaxSize().padding(top = 8.dp)) {
                        when (route) {
                            JabazRoute.Dashboard -> DashboardScreen(
                                snapshot = state.snapshot,
                                onToggleMonitor = {
                                    if (state.snapshot.monitorState == MonitorConnectionState.IDLE) {
                                        viewModel.startMonitoring()
                                    } else {
                                        viewModel.stopMonitoring()
                                    }
                                },
                                onOpenQueueEvent = { evt -> viewModel.triggerManualJoin(evt) },
                                onNavigateAutoJoin = { route = JabazRoute.AutoJoin },
                                onNavigateNotifications = { route = JabazRoute.Notifications },
                                onNavigateActivity = { route = JabazRoute.Activity },
                                onNavigateAccount = { route = JabazRoute.Account }
                            )

                            JabazRoute.Monitor -> MonitorScreen(
                                settings = state.settings,
                                monitorState = state.snapshot.monitorState,
                                hasRelayKey = state.hasRelayKey,
                                queueEvents = state.queueEvents,
                                diagnostics = state.diagnostics,
                                onSaveMonitorConfig = { cfg, key ->
                                    if (viewModel.saveSettings(cfg) && key != null) {
                                        viewModel.saveVaultSecrets(relayKey = key, operatorToken = null)
                                    }
                                },
                                onStartMonitor = { viewModel.startMonitoring() },
                                onStopMonitor = { viewModel.stopMonitoring() },
                                onRunDiagnostics = { viewModel.runDiagnostics() },
                                onOpenQueueEvent = { evt -> viewModel.triggerManualJoin(evt) }
                            )

                            JabazRoute.AutoJoin -> AutoJoinSettingsScreen(
                                settings = state.settings,
                                hasOperatorToken = state.hasOperatorToken,
                                onSave = { cfg, opTok ->
                                    if (viewModel.saveSettings(cfg) && opTok != null) {
                                        viewModel.saveVaultSecrets(relayKey = null, operatorToken = opTok)
                                    }
                                }
                            )

                            JabazRoute.Cps -> CpsBenchmarkScreen(
                                initialTargetCps = state.settings.cpsTarget,
                                stats = state.cpsStats,
                                onSaveTarget = { target ->
                                    viewModel.saveSettings(state.settings.copy(cpsTarget = target))
                                },
                                onStart = { target, dur, mode ->
                                    viewModel.startCpsBenchmark(target, dur, mode)
                                },
                                onTapPad = { viewModel.recordCpsTap() },
                                onStop = { viewModel.stopCpsBenchmark() }
                            )

                            JabazRoute.Notifications -> NotificationSettingsScreen(
                                settings = state.settings,
                                hasPermission = hasNotificationPermission(),
                                onRequestPermission = requestNotificationPermission,
                                onSendTestNotification = { viewModel.sendTestNotification() },
                                onSave = { cfg -> viewModel.saveSettings(cfg) }
                            )

                            JabazRoute.Activity -> ActivityHistoryScreen(
                                logs = state.activityLogs,
                                onClearLogs = { viewModel.clearLogs() }
                            )

                            JabazRoute.Account -> AccountSettingsScreen(
                                auth = state.snapshot.auth,
                                settings = state.settings,
                                vaultBackend = state.vaultBackend,
                                syncRevision = state.snapshot.syncRevision,
                                onLoginOrReconnect = { cid -> viewModel.startDiscordOAuth(cid) },
                                onRefreshSession = { viewModel.refreshDiscordSession() },
                                onLogout = { viewModel.logoutDiscord() },
                                onSaveSettings = { cfg -> viewModel.saveSettings(cfg) },
                                onSyncNow = { viewModel.syncWithRelay() },
                                onClearVault = { viewModel.clearVaultSecrets() },
                                onOpenNotificationSettings = { route = JabazRoute.Notifications }
                            )

                            else -> {}
                        }
                    }
                }
            }
        }
    }
}
