package com.jabaz.queuejoiner

import android.app.Application
import com.jabaz.queuejoiner.auth.DiscordOAuthManager
import com.jabaz.queuejoiner.cps.CpsBenchmarkEngine
import com.jabaz.queuejoiner.data.JabazLocalStore
import com.jabaz.queuejoiner.notifications.NotificationDispatcher
import com.jabaz.queuejoiner.queue.AutoJoinManager
import com.jabaz.queuejoiner.queue.RelayMonitorClient
import com.jabaz.queuejoiner.security.SecureCredentialStore
import com.jabaz.queuejoiner.shared.models.MonitorConnectionState
import com.jabaz.queuejoiner.shared.models.QueueStatus
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

class JabazApplication : Application() {
    lateinit var localStore: JabazLocalStore
        private set
    lateinit var credentialStore: SecureCredentialStore
        private set
    lateinit var oauthManager: DiscordOAuthManager
        private set
    lateinit var relayClient: RelayMonitorClient
        private set
    lateinit var autoJoinManager: AutoJoinManager
        private set
    lateinit var cpsEngine: CpsBenchmarkEngine
        private set
    lateinit var notificationDispatcher: NotificationDispatcher
        private set

    private val _monitorState = MutableStateFlow(MonitorConnectionState.IDLE)
    val monitorState: StateFlow<MonitorConnectionState> = _monitorState.asStateFlow()

    private val _queueStatus = MutableStateFlow(QueueStatus.UNKNOWN)
    val queueStatus: StateFlow<QueueStatus> = _queueStatus.asStateFlow()

    private val _stateTick = MutableStateFlow(0L)
    val stateTick: StateFlow<Long> = _stateTick.asStateFlow()

    override fun onCreate() {
        super.onCreate()
        localStore = JabazLocalStore.create(this)
        credentialStore = SecureCredentialStore.create(this)
        oauthManager = DiscordOAuthManager()
        relayClient = RelayMonitorClient(this)
        autoJoinManager = AutoJoinManager(localStore)
        cpsEngine = CpsBenchmarkEngine()
        notificationDispatcher = NotificationDispatcher(this).apply {
            ensureChannelsCreated()
        }
    }

    fun updateMonitorStatus(state: MonitorConnectionState) {
        _monitorState.value = state
        refreshState()
    }

    fun updateQueueStatus(status: QueueStatus) {
        _queueStatus.value = status
        refreshState()
    }

    fun refreshState() {
        _stateTick.value = System.currentTimeMillis()
    }
}
