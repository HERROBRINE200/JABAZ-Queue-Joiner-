package com.jabaz.queuejoiner.ui

import android.app.Application
import android.content.Intent
import android.net.Uri
import androidx.browser.customtabs.CustomTabsIntent
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.jabaz.queuejoiner.JabazApplication
import com.jabaz.queuejoiner.queue.MobileDestinationOpener
import com.jabaz.queuejoiner.queue.OpenResult
import com.jabaz.queuejoiner.queue.RelayMonitorClient
import com.jabaz.queuejoiner.security.InputValidators
import com.jabaz.queuejoiner.service.QueueMonitorForegroundService
import com.jabaz.queuejoiner.service.QueueMonitorWorker
import com.jabaz.queuejoiner.shared.models.ActivityCategory
import com.jabaz.queuejoiner.shared.models.ActivityLogEntry
import com.jabaz.queuejoiner.shared.models.ActivitySeverity
import com.jabaz.queuejoiner.shared.models.AppSettings
import com.jabaz.queuejoiner.shared.models.AuthConnectionState
import com.jabaz.queuejoiner.shared.models.AuthSessionSummary
import com.jabaz.queuejoiner.shared.models.CpsBenchmarkConfig
import com.jabaz.queuejoiner.shared.models.CpsBenchmarkMode
import com.jabaz.queuejoiner.shared.models.CpsBenchmarkStats
import com.jabaz.queuejoiner.shared.models.DashboardSnapshot
import com.jabaz.queuejoiner.shared.models.DiagnosticCheck
import com.jabaz.queuejoiner.shared.models.DiagnosticStatus
import com.jabaz.queuejoiner.shared.models.JabazConstants
import com.jabaz.queuejoiner.shared.models.JoinAttempt
import com.jabaz.queuejoiner.shared.models.MonitorConnectionState
import com.jabaz.queuejoiner.shared.models.QueueEvent
import com.jabaz.queuejoiner.shared.models.QueueStatus
import com.jabaz.queuejoiner.shared.models.SyncEnvelope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import okhttp3.Request

data class JabazUiState(
    val snapshot: DashboardSnapshot = DashboardSnapshot(),
    val settings: AppSettings = AppSettings(oauthRedirectUri = JabazConstants.DEFAULT_ANDROID_REDIRECT_URI),
    val queueEvents: List<QueueEvent> = emptyList(),
    val joinAttempts: List<JoinAttempt> = emptyList(),
    val activityLogs: List<ActivityLogEntry> = emptyList(),
    val diagnostics: List<DiagnosticCheck> = emptyList(),
    val cpsStats: CpsBenchmarkStats = CpsBenchmarkStats(
        mode = CpsBenchmarkMode.MANUAL_INPUT,
        targetCps = 20,
        elapsedMs = 0L,
        totalEvents = 0L,
        currentCps = 0.0,
        averageCps = 0.0,
        peakCps = 0.0,
        meanIntervalMs = 0.0,
        p95JitterMs = 0.0,
        stabilityPercent = 100.0,
        running = false,
        samplesCps = emptyList()
    ),
    val hasRelayKey: Boolean = false,
    val hasOperatorToken: Boolean = false,
    val vaultBackend: String = "AndroidKeyStore AES-256-GCM",
    val statusBanner: String? = null
)

class JabazViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application as JabazApplication
    private val _uiState = MutableStateFlow(JabazUiState())
    val uiState: StateFlow<JabazUiState> = _uiState.asStateFlow()

    private var monitorStartedMs: Long? = null
    private var appInForeground: Boolean = true

    init {
        refreshAll()
        viewModelScope.launch {
            app.stateTick.collect { refreshAll() }
        }
        viewModelScope.launch {
            while (true) {
                delay(1000L)
                if (monitorStartedMs != null) {
                    refreshAll()
                }
            }
        }
    }

    fun setForeground(inForeground: Boolean) {
        appInForeground = inForeground
    }

    fun clearBanner() {
        _uiState.value = _uiState.value.copy(statusBanner = null)
    }

    fun postBanner(msg: String) {
        _uiState.value = _uiState.value.copy(statusBanner = msg)
    }

    fun refreshAll() {
        val settings = app.localStore.loadSettings().let {
            if (it.oauthRedirectUri.isBlank() || it.oauthRedirectUri.startsWith("http://127.0.0.1")) {
                it.copy(oauthRedirectUri = JabazConstants.DEFAULT_ANDROID_REDIRECT_URI)
            } else it
        }
        var auth = app.localStore.loadAuthSummary()
        auth = auth.copy(state = app.oauthManager.evaluateSessionLifecycle(auth))

        val events = app.localStore.listQueueEvents(100)
        val attempts = app.localStore.listJoinAttempts(100)
        val logs = app.localStore.listActivityLogs(200)
        val secrets = runCatching { app.credentialStore.load() }.getOrNull()

        val monState = app.monitorState.value
        val uptime = monitorStartedMs?.let { ((System.currentTimeMillis() - it) / 1000L).coerceAtLeast(0L) } ?: 0L

        val snap = DashboardSnapshot(
            auth = auth,
            monitorState = monState,
            monitoringUptimeSecs = uptime,
            queueStatus = app.queueStatus.value,
            lastQueueEvent = events.firstOrNull(),
            lastJoinAttempt = attempts.firstOrNull(),
            autoJoin = settings.autoJoin,
            recentActivity = logs.take(10),
            syncRevision = app.localStore.getSyncRevision()
        )

        _uiState.value = _uiState.value.copy(
            snapshot = snap,
            settings = settings,
            queueEvents = events,
            joinAttempts = attempts,
            activityLogs = logs,
            cpsStats = app.cpsEngine.stats(),
            hasRelayKey = !secrets?.relayApiKey.isNullOrBlank(),
            hasOperatorToken = !secrets?.operatorApiToken.isNullOrBlank(),
            vaultBackend = app.credentialStore.backendDescription
        )
    }

    fun saveSettings(updated: AppSettings): Boolean {
        val normalized = updated.copy(updatedAtEpochMs = System.currentTimeMillis())
        val check = InputValidators.validateSettings(normalized)
        if (check.isFailure) {
            postBanner(check.exceptionOrNull()?.message ?: "Invalid configuration")
            return false
        }
        app.localStore.saveSettings(normalized)
        if (normalized.foregroundServiceEnabled && app.monitorState.value == MonitorConnectionState.ACTIVE) {
            QueueMonitorForegroundService.startIfPermitted(app)
        } else if (!normalized.foregroundServiceEnabled) {
            QueueMonitorForegroundService.stop(app)
        }
        if (normalized.monitor.relayBaseUrl.isNotBlank()) {
            QueueMonitorWorker.schedule(app, normalized.batterySaverPollingMinutes)
        } else {
            QueueMonitorWorker.cancel(app)
        }
        app.localStore.appendActivity(
            ActivityCategory.SETTINGS,
            ActivitySeverity.INFO,
            "Mobile preferences updated",
            "Auto-Join=${normalized.autoJoin.enabled}, ForegroundSvc=${normalized.foregroundServiceEnabled}"
        )
        refreshAll()
        postBanner("Settings saved.")
        return true
    }

    fun saveVaultSecrets(relayKey: String?, operatorToken: String?) {
        runCatching {
            val cur = app.credentialStore.load()
            app.credentialStore.save(
                cur.copy(
                    relayApiKey = relayKey?.trim()?.takeIf { it.isNotEmpty() } ?: cur.relayApiKey,
                    operatorApiToken = operatorToken?.trim()?.takeIf { it.isNotEmpty() } ?: cur.operatorApiToken
                )
            )
            app.localStore.appendActivity(
                ActivityCategory.SECURITY,
                ActivitySeverity.SUCCESS,
                "Encrypted keystore updated",
                "Credentials encrypted with ${app.credentialStore.backendDescription}"
            )
            refreshAll()
            postBanner("Credentials encrypted in AndroidKeyStore.")
        }.onFailure {
            postBanner(it.message ?: "Failed to encrypt credentials")
        }
    }

    fun startDiscordOAuth(clientId: String) {
        val cleanId = clientId.trim()
        val settings = _uiState.value.settings.copy(
            discordClientId = cleanId,
            oauthRedirectUri = JabazConstants.DEFAULT_ANDROID_REDIRECT_URI
        )
        if (!saveSettings(settings)) return

        runCatching {
            val (_, authUrl) = app.oauthManager.stateValidator.createChallenge(
                clientId = cleanId,
                redirectUri = JabazConstants.DEFAULT_ANDROID_REDIRECT_URI
            )
            val curAuth = app.localStore.loadAuthSummary().copy(
                state = AuthConnectionState.AUTHENTICATING,
                clientId = cleanId,
                redirectUri = JabazConstants.DEFAULT_ANDROID_REDIRECT_URI,
                lastError = null
            )
            app.localStore.saveAuthSummary(curAuth)
            refreshAll()

            val customTabs = CustomTabsIntent.Builder().build()
            customTabs.intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            customTabs.launchUrl(app, Uri.parse(authUrl))
        }.onFailure {
            postBanner(it.message ?: "Unable to launch Discord OAuth2")
        }
    }

    fun handleOAuthCallbackUri(uri: Uri) {
        viewModelScope.launch {
            val parsed = app.oauthManager.parseDeepLinkCallback(uri)
            if (parsed.isFailure) {
                val msg = parsed.exceptionOrNull()?.message ?: "OAuth callback rejected"
                app.localStore.saveAuthSummary(
                    app.localStore.loadAuthSummary().copy(
                        state = AuthConnectionState.ERROR,
                        lastError = msg
                    )
                )
                postBanner(msg)
                refreshAll()
                return@launch
            }

            val (code, state) = parsed.getOrThrow()
            val challenge = runCatching {
                app.oauthManager.stateValidator.validateAndConsume(
                    returnedState = state,
                    expectedRedirectUri = JabazConstants.DEFAULT_ANDROID_REDIRECT_URI
                )
            }
            if (challenge.isFailure) {
                val msg = challenge.exceptionOrNull()?.message ?: "State verification failed"
                app.localStore.appendActivity(ActivityCategory.SECURITY, ActivitySeverity.ERROR, "OAuth CSRF check failed", msg)
                postBanner(msg)
                refreshAll()
                return@launch
            }

            val exchanged = app.oauthManager.exchangeCode(challenge.getOrThrow(), code)
            exchanged.onSuccess { authRes ->
                val curSecrets = runCatching { app.credentialStore.load() }.getOrDefault(com.jabaz.queuejoiner.security.AndroidVaultSecrets())
                app.credentialStore.save(
                    curSecrets.copy(
                        oauthAccessToken = authRes.accessToken,
                        oauthRefreshToken = authRes.refreshToken
                    )
                )
                app.localStore.saveAuthSummary(authRes.summary)
                app.localStore.appendActivity(
                    ActivityCategory.AUTH,
                    ActivitySeverity.SUCCESS,
                    "Discord OAuth2 connected",
                    "Authenticated @${authRes.summary.user?.username ?: "user"} via PKCE."
                )
                postBanner("Connected to Discord!")
            }.onFailure { err ->
                val msg = err.message ?: "Token exchange error"
                app.localStore.saveAuthSummary(
                    app.localStore.loadAuthSummary().copy(state = AuthConnectionState.ERROR, lastError = msg)
                )
                postBanner(msg)
            }
            refreshAll()
        }
    }

    fun refreshDiscordSession() {
        viewModelScope.launch {
            val secrets = runCatching { app.credentialStore.load() }.getOrNull()
            val refreshTok = secrets?.oauthRefreshToken
            val auth = app.localStore.loadAuthSummary()
            if (refreshTok.isNullOrBlank()) {
                postBanner("No refresh token stored. Re-login with Discord.")
                return@launch
            }
            app.oauthManager.refreshSession(auth.clientId, auth.redirectUri, refreshTok)
                .onSuccess { res ->
                    app.credentialStore.save(secrets.copy(oauthAccessToken = res.accessToken, oauthRefreshToken = res.refreshToken ?: refreshTok))
                    app.localStore.saveAuthSummary(res.summary)
                    postBanner("Session refreshed.")
                }
                .onFailure { postBanner(it.message ?: "Refresh failed") }
            refreshAll()
        }
    }

    fun logoutDiscord() {
        viewModelScope.launch {
            val auth = app.localStore.loadAuthSummary()
            val secrets = runCatching { app.credentialStore.load() }.getOrNull()
            if (!secrets?.oauthAccessToken.isNullOrBlank()) {
                app.oauthManager.revokeToken(auth.clientId, secrets!!.oauthAccessToken!!)
            }
            if (secrets != null) {
                app.credentialStore.save(secrets.copy(oauthAccessToken = null, oauthRefreshToken = null))
            }
            app.localStore.saveAuthSummary(
                AuthSessionSummary(clientId = auth.clientId, redirectUri = auth.redirectUri)
            )
            app.localStore.appendActivity(ActivityCategory.AUTH, ActivitySeverity.INFO, "Logged out", "Discord token revoked and wiped.")
            refreshAll()
            postBanner("Logged out of Discord.")
        }
    }

    fun startMonitoring() {
        val settings = _uiState.value.settings
        if (settings.monitor.relayBaseUrl.isBlank()) {
            postBanner("Configure Bot Relay URL in Queue Monitor first.")
            return
        }
        monitorStartedMs = System.currentTimeMillis()
        if (settings.foregroundServiceEnabled) {
            QueueMonitorForegroundService.startIfPermitted(app)
            postBanner("Foreground monitor service started.")
            return
        }

        val relayKey = runCatching { app.credentialStore.load().relayApiKey }.getOrNull()
        app.relayClient.start(
            scope = viewModelScope,
            config = settings.monitor,
            relayApiKey = relayKey,
            listener = object : RelayMonitorClient.Listener {
                override fun onStateChanged(state: MonitorConnectionState, detail: String) {
                    app.updateMonitorStatus(state)
                    app.localStore.appendActivity(
                        ActivityCategory.MONITOR,
                        if (state == MonitorConnectionState.ACTIVE) ActivitySeverity.SUCCESS else ActivitySeverity.WARNING,
                        "Monitor ${state.name}",
                        detail
                    )
                }

                override fun onQueueEvent(event: QueueEvent) {
                    if (!app.localStore.insertQueueEvent(event)) return
                    val curSettings = app.localStore.loadSettings()
                    app.notificationDispatcher.notifyQueueEvent(event, curSettings.notifications)
                    if (event.status == QueueStatus.OPEN && curSettings.autoJoin.enabled) {
                        viewModelScope.launch {
                            val opTok = runCatching { app.credentialStore.load().operatorApiToken }.getOrNull()
                            val attempt = app.autoJoinManager.handleQueueEvent(
                                event = event,
                                settings = curSettings,
                                operatorApiToken = opTok,
                                opener = mobileOpener(),
                                isAppInForeground = appInForeground
                            )
                            app.notificationDispatcher.notifyJoinAttempt(attempt, curSettings.notifications)
                            refreshAll()
                        }
                    } else {
                        refreshAll()
                    }
                }

                override fun onQueueStatusSynced(status: QueueStatus) {
                    app.updateQueueStatus(status)
                }
            }
        )
        QueueMonitorWorker.schedule(app, settings.batterySaverPollingMinutes)
        refreshAll()
    }

    fun stopMonitoring() {
        monitorStartedMs = null
        app.relayClient.stop()
        QueueMonitorForegroundService.stop(app)
        app.updateMonitorStatus(MonitorConnectionState.IDLE)
        app.localStore.appendActivity(ActivityCategory.MONITOR, ActivitySeverity.INFO, "Monitor stopped", "Paused by user.")
        refreshAll()
    }

    fun triggerManualJoin(event: QueueEvent) {
        viewModelScope.launch {
            val settings = _uiState.value.settings
            val opTok = runCatching { app.credentialStore.load().operatorApiToken }.getOrNull()
            val attempt = app.autoJoinManager.handleQueueEvent(
                event = event,
                settings = settings,
                operatorApiToken = opTok,
                opener = mobileOpener(),
                isAppInForeground = true,
                isManualOverride = true
            )
            postBanner(attempt.message)
            refreshAll()
        }
    }

    private fun mobileOpener() = MobileDestinationOpener { url, inForeground ->
        if (!inForeground) {
            OpenResult.DeferredToNotificationAction
        } else {
            runCatching {
                val tabs = CustomTabsIntent.Builder().build()
                tabs.intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                tabs.launchUrl(app, Uri.parse(url))
                OpenResult.OpenedImmediately
            }.getOrElse { OpenResult.Failed(it.message ?: "Unable to launch browser") }
        }
    }

    fun startCpsBenchmark(targetCps: Int, durationSecs: Int, mode: CpsBenchmarkMode) {
        val cfg = CpsBenchmarkConfig(
            targetCps = InputValidators.clampCpsTarget(targetCps),
            durationSecs = durationSecs,
            mode = mode
        )
        val st = if (mode == CpsBenchmarkMode.SYNTHETIC_TIMER) {
            app.cpsEngine.startSynthetic(viewModelScope, cfg) { live ->
                _uiState.value = _uiState.value.copy(cpsStats = live)
            }
        } else {
            app.cpsEngine.start(cfg)
        }
        _uiState.value = _uiState.value.copy(cpsStats = st)
    }

    fun recordCpsTap() {
        _uiState.value = _uiState.value.copy(cpsStats = app.cpsEngine.recordManualTap())
    }

    fun stopCpsBenchmark() {
        _uiState.value = _uiState.value.copy(cpsStats = app.cpsEngine.stop())
    }

    fun syncWithRelay() {
        viewModelScope.launch {
            val settings = _uiState.value.settings
            if (settings.monitor.relayBaseUrl.isBlank()) {
                postBanner("Relay Base URL required for sync.")
                return@launch
            }
            val relayKey = runCatching { app.credentialStore.load().relayApiKey }.getOrNull()
            val env = SyncEnvelope(
                deviceId = app.localStore.getOrCreateDeviceId(),
                platform = "android",
                revision = app.localStore.getSyncRevision(),
                sentAtEpochMs = System.currentTimeMillis(),
                settings = settings,
                events = app.localStore.listQueueEvents(50),
                joinAttempts = app.localStore.listJoinAttempts(50)
            )
            app.relayClient.syncWithRelay(settings.monitor.relayBaseUrl, relayKey, env)
                .onSuccess { resp ->
                    resp.envelope.events.forEach { app.localStore.insertQueueEvent(it) }
                    resp.envelope.joinAttempts.forEach { app.localStore.upsertJoinAttempt(it) }
                    app.localStore.setSyncRevision(resp.envelope.revision)
                    app.localStore.appendActivity(ActivityCategory.SYNC, ActivitySeverity.SUCCESS, "Relay sync complete", "Revision ${resp.envelope.revision}")
                    postBanner("Synced revision ${resp.envelope.revision}.")
                }
                .onFailure { postBanner(it.message ?: "Sync failed") }
            refreshAll()
        }
    }

    fun runDiagnostics() {
        viewModelScope.launch(kotlinx.coroutines.Dispatchers.IO) {
            val now = System.currentTimeMillis()
            val settings = _uiState.value.settings
            val checks = ArrayList<DiagnosticCheck>()

            val vaultOk = runCatching { app.credentialStore.load() }.isSuccess
            checks.add(
                DiagnosticCheck(
                    id = "keystore",
                    name = "AndroidKeyStore Vault",
                    status = if (vaultOk) DiagnosticStatus.PASS else DiagnosticStatus.FAIL,
                    latencyMs = 1,
                    summary = if (vaultOk) app.credentialStore.backendDescription else "Vault error",
                    checkedAtEpochMs = now
                )
            )

            val notifOk = app.notificationDispatcher.hasNotificationPermission()
            checks.add(
                DiagnosticCheck(
                    id = "notifications",
                    name = "Android Notification Permission",
                    status = if (notifOk) DiagnosticStatus.PASS else DiagnosticStatus.WARN,
                    summary = if (notifOk) "POST_NOTIFICATIONS granted" else "Permission needed for heads-up alerts",
                    remediation = if (!notifOk) "Grant notification permission in Android Settings" else null,
                    checkedAtEpochMs = now
                )
            )

            val discordReach = runCatching {
                val start = System.nanoTime()
                val req = Request.Builder().url("https://discord.com/api/v10/gateway").get().build()
                OkHttpClient().newCall(req).execute().use { resp ->
                    if (!resp.isSuccessful) throw IllegalStateException("HTTP ${resp.code}")
                    (System.nanoTime() - start) / 1_000_000L
                }
            }
            checks.add(
                DiagnosticCheck(
                    id = "discord_api",
                    name = "Discord API Gateway Reachability",
                    status = if (discordReach.isSuccess) DiagnosticStatus.PASS else DiagnosticStatus.FAIL,
                    latencyMs = discordReach.getOrNull(),
                    summary = discordReach.fold(
                        onSuccess = { "GET /api/v10/gateway ok (${it}ms)" },
                        onFailure = { it.message ?: "Unreachable" }
                    ),
                    checkedAtEpochMs = now
                )
            )

            if (settings.monitor.relayBaseUrl.isNotBlank()) {
                val rel = app.relayClient.probeHealth(settings.monitor.relayBaseUrl)
                checks.add(
                    rel.fold(
                        onSuccess = { (h, lat) ->
                            DiagnosticCheck(
                                id = "relay",
                                name = "JABAZ Bot Relay",
                                status = if (h.discordGatewayConnected) DiagnosticStatus.PASS else DiagnosticStatus.WARN,
                                latencyMs = lat,
                                summary = "Relay reachable (${lat}ms); Discord Gateway=${h.discordGatewayConnected}",
                                checkedAtEpochMs = now
                            )
                        },
                        onFailure = { err ->
                            DiagnosticCheck(
                                id = "relay",
                                name = "JABAZ Bot Relay",
                                status = DiagnosticStatus.FAIL,
                                summary = err.message ?: "Relay unreachable",
                                checkedAtEpochMs = now
                            )
                        }
                    )
                )
            } else {
                checks.add(
                    DiagnosticCheck(
                        id = "relay",
                        name = "JABAZ Bot Relay",
                        status = DiagnosticStatus.UNCONFIGURED,
                        summary = "Relay Base URL not set.",
                        remediation = "Configure Bot Relay URL in Queue Monitoring.",
                        checkedAtEpochMs = now
                    )
                )
            }

            _uiState.value = _uiState.value.copy(diagnostics = checks)
        }
    }

    fun sendTestNotification() {
        val sample = QueueEvent(
            eventId = "diag-${System.currentTimeMillis()}",
            idempotencyKey = "diag-test",
            guildId = _uiState.value.settings.monitor.guildId.ifBlank { "000000000000000000" },
            channelId = _uiState.value.settings.monitor.channelId.ifBlank { "000000000000000000" },
            messageId = "000000000000000000",
            status = QueueStatus.OPEN,
            title = "Notification Channel Check",
            rawExcerpt = "JABAZ Android notification pipeline verified.",
            destinationKind = com.jabaz.queuejoiner.shared.models.QueueDestinationKind.NONE,
            confidenceScore = 1.0,
            sourceMode = com.jabaz.queuejoiner.shared.models.MonitorSourceMode.BOT_RELAY,
            detectedAtEpochMs = System.currentTimeMillis(),
            sourceTimestampEpochMs = System.currentTimeMillis()
        )
        val ok = app.notificationDispatcher.notifyQueueEvent(sample, _uiState.value.settings.notifications)
        postBanner(if (ok) "Test notification posted." else "Grant notification permission or enable alerts first.")
    }

    fun clearLogs() {
        app.localStore.clearActivityLogs()
        refreshAll()
    }

    fun clearVaultSecrets() {
        app.credentialStore.clear()
        app.localStore.saveAuthSummary(AuthSessionSummary())
        refreshAll()
        postBanner("Encrypted keystore wiped.")
    }
}
