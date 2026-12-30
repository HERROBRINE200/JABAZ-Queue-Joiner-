package com.jabaz.queuejoiner.queue

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import com.jabaz.queuejoiner.security.InputValidators
import com.jabaz.queuejoiner.shared.contracts.RelayEndpoints
import com.jabaz.queuejoiner.shared.contracts.RelayEventsResponse
import com.jabaz.queuejoiner.shared.contracts.RelayHealthResponse
import com.jabaz.queuejoiner.shared.contracts.RelayWsClientEnvelope
import com.jabaz.queuejoiner.shared.contracts.RelayWsEnvelope
import com.jabaz.queuejoiner.shared.contracts.SyncResponse
import com.jabaz.queuejoiner.shared.models.MonitorConfig
import com.jabaz.queuejoiner.shared.models.MonitorConnectionState
import com.jabaz.queuejoiner.shared.models.QueueEvent
import com.jabaz.queuejoiner.shared.models.QueueStatus
import com.jabaz.queuejoiner.shared.models.SyncEnvelope
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import java.util.concurrent.TimeUnit

class RelayMonitorClient(
    private val context: Context,
    private val http: OkHttpClient = OkHttpClient.Builder()
        .pingInterval(25, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .build()
) {
    private val json = Json { ignoreUnknownKeys = true }
    private var monitorJob: Job? = null
    private var activeWebSocket: WebSocket? = null
    private var networkCallback: ConnectivityManager.NetworkCallback? = null
    @Volatile private var shouldRun = false
    @Volatile private var reconnectAttempt = 0

    interface Listener {
        fun onStateChanged(state: MonitorConnectionState, detail: String)
        fun onQueueEvent(event: QueueEvent)
        fun onQueueStatusSynced(status: QueueStatus)
    }

    fun start(
        scope: CoroutineScope,
        config: MonitorConfig,
        relayApiKey: String?,
        listener: Listener
    ) {
        stop()
        val baseCheck = InputValidators.validateDestinationUrl(config.relayBaseUrl, emptyList(), false)
        if (baseCheck.isFailure) {
            listener.onStateChanged(
                MonitorConnectionState.ERROR,
                baseCheck.exceptionOrNull()?.message ?: "Invalid Relay URL"
            )
            return
        }
        val baseUrl = baseCheck.getOrThrow().trimEnd('/')
        shouldRun = true
        reconnectAttempt = 0

        registerNetworkCallback(scope, baseUrl, config, relayApiKey, listener)
        monitorJob = scope.launch(Dispatchers.IO) {
            connectLoop(baseUrl, config, relayApiKey, listener)
        }
    }

    fun stop() {
        shouldRun = false
        monitorJob?.cancel()
        monitorJob = null
        activeWebSocket?.close(1000, "User stopped monitor")
        activeWebSocket = null
        unregisterNetworkCallback()
    }

    private suspend fun connectLoop(
        baseUrl: String,
        config: MonitorConfig,
        relayApiKey: String?,
        listener: Listener
    ) {
        val wsUrl = baseUrl
            .replaceFirst("https://", "wss://")
            .replaceFirst("http://", "ws://") + RelayEndpoints.WS

        while (shouldRun) {
            listener.onStateChanged(
                if (reconnectAttempt == 0) MonitorConnectionState.CONNECTING else MonitorConnectionState.RECONNECTING,
                "Connecting to JABAZ Bot Relay (attempt ${reconnectAttempt + 1})"
            )

            val closedSignal = kotlinx.coroutines.CompletableDeferred<Unit>()
            val reqBuilder = Request.Builder().url(wsUrl)
            if (!relayApiKey.isNullOrBlank()) {
                reqBuilder.header("Authorization", "Bearer ${relayApiKey.trim()}")
            }

            activeWebSocket = http.newWebSocket(reqBuilder.build(), object : WebSocketListener() {
                override fun onOpen(webSocket: WebSocket, response: Response) {
                    reconnectAttempt = 0
                    val sub = json.encodeToString(
                        RelayWsClientEnvelope(
                            type = "subscribe",
                            guildId = config.guildId,
                            channelId = config.channelId
                        )
                    )
                    webSocket.send(sub)
                    listener.onStateChanged(MonitorConnectionState.ACTIVE, "Connected to Bot Relay")
                }

                override fun onMessage(webSocket: WebSocket, text: String) {
                    runCatching { json.decodeFromString<RelayWsEnvelope>(text) }.onSuccess { env ->
                        when (env.type) {
                            "welcome", "status_update" -> {
                                env.queueStatus?.let { listener.onQueueStatusSynced(it) }
                            }
                            "queue_event" -> {
                                env.event?.let { listener.onQueueEvent(it) }
                            }
                            "error" -> {
                                listener.onStateChanged(
                                    MonitorConnectionState.ERROR,
                                    env.message ?: "Relay error"
                                )
                            }
                        }
                    }
                }

                override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                    webSocket.close(1000, null)
                    closedSignal.complete(Unit)
                }

                override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                    listener.onStateChanged(
                        MonitorConnectionState.RECONNECTING,
                        InputValidators.redactSecrets(t.message ?: "WebSocket disconnected")
                    )
                    closedSignal.complete(Unit)
                }
            })

            closedSignal.await()
            if (!shouldRun) break

            reconnectAttempt += 1
            val delayMs = QueueDetectionEngine.computeReconnectBackoffMs(
                reconnectAttempt,
                config.reconnectBaseDelayMs,
                config.reconnectMaxDelayMs
            )
            delay(delayMs)
        }
    }

    private fun registerNetworkCallback(
        scope: CoroutineScope,
        baseUrl: String,
        config: MonitorConfig,
        relayApiKey: String?,
        listener: Listener
    ) {
        val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return
        val req = NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .build()
        val cb = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                if (shouldRun && activeWebSocket == null) {
                    reconnectAttempt = 0
                    monitorJob?.cancel()
                    monitorJob = scope.launch(Dispatchers.IO) {
                        connectLoop(baseUrl, config, relayApiKey, listener)
                    }
                }
            }

            override fun onLost(network: Network) {
                if (shouldRun) {
                    listener.onStateChanged(
                        MonitorConnectionState.RECONNECTING,
                        "Network unavailable; awaiting connectivity recovery"
                    )
                }
            }
        }
        networkCallback = cb
        runCatching { cm.registerNetworkCallback(req, cb) }
    }

    private fun unregisterNetworkCallback() {
        val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return
        networkCallback?.let { runCatching { cm.unregisterNetworkCallback(it) } }
        networkCallback = null
    }

    suspend fun probeHealth(baseUrl: String): Result<Pair<RelayHealthResponse, Long>> = withContext(Dispatchers.IO) {
        runCatching {
            val clean = InputValidators.validateDestinationUrl(baseUrl, emptyList(), false).getOrThrow().trimEnd('/')
            val start = System.nanoTime()
            val req = Request.Builder().url("$clean${RelayEndpoints.HEALTH}").get().build()
            http.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) throw IllegalStateException("Relay health HTTP ${resp.code}")
                val latency = (System.nanoTime() - start) / 1_000_000L
                val parsed = json.decodeFromString<RelayHealthResponse>(resp.body?.string().orEmpty())
                parsed to latency
            }
        }
    }

    suspend fun fetchRecentEvents(baseUrl: String, relayApiKey: String?): Result<RelayEventsResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val clean = InputValidators.validateDestinationUrl(baseUrl, emptyList(), false).getOrThrow().trimEnd('/')
            val reqBuilder = Request.Builder().url("$clean${RelayEndpoints.EVENTS}?limit=25").get()
            if (!relayApiKey.isNullOrBlank()) reqBuilder.header("Authorization", "Bearer ${relayApiKey.trim()}")
            http.newCall(reqBuilder.build()).execute().use { resp ->
                if (!resp.isSuccessful) throw IllegalStateException("Relay events HTTP ${resp.code}")
                json.decodeFromString<RelayEventsResponse>(resp.body?.string().orEmpty())
            }
        }
    }

    suspend fun syncWithRelay(
        baseUrl: String,
        relayApiKey: String?,
        envelope: SyncEnvelope
    ): Result<SyncResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val clean = InputValidators.validateDestinationUrl(baseUrl, emptyList(), false).getOrThrow().trimEnd('/')
            val payload = json.encodeToString(envelope)
            val reqBuilder = Request.Builder()
                .url("$clean${RelayEndpoints.SYNC}")
                .post(payload.toRequestBody("application/json".toMediaType()))
            if (!relayApiKey.isNullOrBlank()) reqBuilder.header("Authorization", "Bearer ${relayApiKey.trim()}")
            http.newCall(reqBuilder.build()).execute().use { resp ->
                if (!resp.isSuccessful) throw IllegalStateException("Relay sync HTTP ${resp.code}")
                json.decodeFromString<SyncResponse>(resp.body?.string().orEmpty())
            }
        }
    }
}
