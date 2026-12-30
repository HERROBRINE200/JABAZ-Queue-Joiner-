package com.jabaz.queuejoiner.auth

import android.net.Uri
import com.jabaz.queuejoiner.security.InputValidators
import com.jabaz.queuejoiner.shared.models.AuthConnectionState
import com.jabaz.queuejoiner.shared.models.AuthSessionSummary
import com.jabaz.queuejoiner.shared.models.DiscordUserProfile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import okhttp3.FormBody
import okhttp3.OkHttpClient
import okhttp3.Request
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64

data class PendingOAuthChallenge(
    val state: String,
    val codeVerifier: String,
    val codeChallenge: String,
    val clientId: String,
    val redirectUri: String,
    val scopes: List<String>,
    val createdAtEpochMs: Long,
    val expiresAtEpochMs: Long,
    var consumed: Boolean = false
)

@Serializable
data class DiscordTokenPayload(
    @SerialName("access_token") val accessToken: String,
    @SerialName("token_type") val tokenType: String,
    @SerialName("expires_in") val expiresIn: Long,
    @SerialName("refresh_token") val refreshToken: String? = null,
    val scope: String
)

@Serializable
private data class DiscordUserPayload(
    val id: String,
    val username: String,
    @SerialName("global_name") val globalName: String? = null,
    val avatar: String? = null
)

data class AuthenticatedOAuthResult(
    val summary: AuthSessionSummary,
    val accessToken: String,
    val refreshToken: String?
)

class OAuthStateValidator {
    private val rng = SecureRandom()
    private val pending = LinkedHashMap<String, PendingOAuthChallenge>()

    fun createChallenge(
        clientId: String,
        redirectUri: String,
        scopes: List<String> = listOf("identify"),
        nowEpochMs: Long = System.currentTimeMillis()
    ): Pair<PendingOAuthChallenge, String> {
        val trimmedId = clientId.trim()
        require(InputValidators.isValidSnowflake(trimmedId)) {
            "Discord Client ID must be a valid 17-20 digit Snowflake"
        }
        val validRedirect = InputValidators.validateRedirectUri(redirectUri).getOrThrow()
        val safeScopes = scopes.filter { it == "identify" || it == "guilds" }.ifEmpty { listOf("identify") }

        val stateBytes = ByteArray(32).also { rng.nextBytes(it) }
        val verifierBytes = ByteArray(48).also { rng.nextBytes(it) }
        val encoder = Base64.getUrlEncoder().withoutPadding()
        val state = encoder.encodeToString(stateBytes)
        val verifier = encoder.encodeToString(verifierBytes)
        val challenge = computePkceS256(verifier)

        pending.entries.removeIf { it.value.consumed || nowEpochMs > it.value.expiresAtEpochMs }

        val entry = PendingOAuthChallenge(
            state = state,
            codeVerifier = verifier,
            codeChallenge = challenge,
            clientId = trimmedId,
            redirectUri = validRedirect,
            scopes = safeScopes,
            createdAtEpochMs = nowEpochMs,
            expiresAtEpochMs = nowEpochMs + 300_000L
        )
        pending[state] = entry

        val authUrl = buildString {
            append("https://discord.com/oauth2/authorize")
            append("?client_id=").append(urlEncode(trimmedId))
            append("&response_type=code")
            append("&redirect_uri=").append(urlEncode(validRedirect))
            append("&scope=").append(urlEncode(safeScopes.joinToString(" ")))
            append("&state=").append(urlEncode(state))
            append("&code_challenge=").append(urlEncode(challenge))
            append("&code_challenge_method=S256")
            append("&prompt=consent")
        }
        return entry to authUrl
    }

    fun validateAndConsume(
        returnedState: String,
        expectedRedirectUri: String,
        nowEpochMs: Long = System.currentTimeMillis()
    ): PendingOAuthChallenge {
        val candidate = returnedState.trim()
        require(candidate.isNotEmpty()) { "OAuth2 state parameter is missing" }

        val matchedKey = pending.keys.firstOrNull { key ->
            MessageDigest.isEqual(key.toByteArray(), candidate.toByteArray())
        } ?: throw SecurityException("OAuth2 state verification failed (CSRF protection)")

        val entry = pending[matchedKey]!!
        if (entry.consumed) {
            throw SecurityException("OAuth2 state already consumed (replay blocked)")
        }
        if (nowEpochMs > entry.expiresAtEpochMs) {
            entry.consumed = true
            throw SecurityException("OAuth2 state expired; restart Discord login")
        }
        if (entry.redirectUri != expectedRedirectUri.trim()) {
            throw SecurityException("OAuth2 redirect URI mismatch")
        }
        entry.consumed = true
        return entry
    }

    companion object {
        fun computePkceS256(verifier: String): String {
            val digest = MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray())
            return Base64.getUrlEncoder().withoutPadding().encodeToString(digest)
        }

        private fun urlEncode(value: String): String =
            java.net.URLEncoder.encode(value, "UTF-8").replace("+", "%20")
    }
}

class DiscordOAuthManager(
    private val http: OkHttpClient = OkHttpClient()
) {
    private val json = Json { ignoreUnknownKeys = true }
    val stateValidator = OAuthStateValidator()

    suspend fun exchangeCode(
        challenge: PendingOAuthChallenge,
        code: String,
        nowEpochMs: Long = System.currentTimeMillis()
    ): Result<AuthenticatedOAuthResult> = withContext(Dispatchers.IO) {
        runCatching {
            val cleanCode = code.trim()
            require(cleanCode.isNotEmpty() && cleanCode.length <= 256) {
                "Invalid authorization code"
            }
            val body = FormBody.Builder()
                .add("client_id", challenge.clientId)
                .add("grant_type", "authorization_code")
                .add("code", cleanCode)
                .add("redirect_uri", challenge.redirectUri)
                .add("code_verifier", challenge.codeVerifier)
                .build()
            val req = Request.Builder()
                .url("https://discord.com/api/v10/oauth2/token")
                .post(body)
                .build()

            val tokenPayload = http.newCall(req).execute().use { resp ->
                val raw = resp.body?.string().orEmpty()
                if (!resp.isSuccessful) {
                    throw IllegalStateException(
                        "Discord token exchange failed (${resp.code}): ${InputValidators.redactSecrets(raw)}"
                    )
                }
                json.decodeFromString<DiscordTokenPayload>(raw)
            }

            val profile = fetchUserProfile(tokenPayload.accessToken)
            val expiresAt = nowEpochMs + tokenPayload.expiresIn.coerceAtLeast(60L) * 1000L
            val summary = AuthSessionSummary(
                state = AuthConnectionState.CONNECTED,
                user = profile,
                scopes = tokenPayload.scope.split(" ").filter { it.isNotBlank() },
                expiresAtEpochMs = expiresAt,
                connectedAtEpochMs = nowEpochMs,
                hasRefreshToken = !tokenPayload.refreshToken.isNullOrBlank(),
                clientId = challenge.clientId,
                redirectUri = challenge.redirectUri,
                lastError = null
            )
            AuthenticatedOAuthResult(
                summary = summary,
                accessToken = tokenPayload.accessToken,
                refreshToken = tokenPayload.refreshToken
            )
        }
    }

    suspend fun refreshSession(
        clientId: String,
        redirectUri: String,
        refreshToken: String,
        nowEpochMs: Long = System.currentTimeMillis()
    ): Result<AuthenticatedOAuthResult> = withContext(Dispatchers.IO) {
        runCatching {
            require(InputValidators.isValidSnowflake(clientId)) { "Invalid Discord Client ID" }
            val body = FormBody.Builder()
                .add("client_id", clientId.trim())
                .add("grant_type", "refresh_token")
                .add("refresh_token", refreshToken.trim())
                .build()
            val req = Request.Builder()
                .url("https://discord.com/api/v10/oauth2/token")
                .post(body)
                .build()
            val tokenPayload = http.newCall(req).execute().use { resp ->
                val raw = resp.body?.string().orEmpty()
                if (!resp.isSuccessful) {
                    throw IllegalStateException(
                        "Session refresh failed (${resp.code}): ${InputValidators.redactSecrets(raw)}"
                    )
                }
                json.decodeFromString<DiscordTokenPayload>(raw)
            }
            val profile = fetchUserProfile(tokenPayload.accessToken)
            val expiresAt = nowEpochMs + tokenPayload.expiresIn.coerceAtLeast(60L) * 1000L
            AuthenticatedOAuthResult(
                summary = AuthSessionSummary(
                    state = AuthConnectionState.CONNECTED,
                    user = profile,
                    scopes = tokenPayload.scope.split(" ").filter { it.isNotBlank() },
                    expiresAtEpochMs = expiresAt,
                    connectedAtEpochMs = nowEpochMs,
                    hasRefreshToken = !tokenPayload.refreshToken.isNullOrBlank(),
                    clientId = clientId.trim(),
                    redirectUri = redirectUri.trim(),
                    lastError = null
                ),
                accessToken = tokenPayload.accessToken,
                refreshToken = tokenPayload.refreshToken
            )
        }
    }

    suspend fun revokeToken(clientId: String, accessToken: String) = withContext(Dispatchers.IO) {
        if (clientId.isBlank() || accessToken.isBlank()) return@withContext
        runCatching {
            val body = FormBody.Builder()
                .add("client_id", clientId.trim())
                .add("token", accessToken.trim())
                .build()
            val req = Request.Builder()
                .url("https://discord.com/api/v10/oauth2/token/revoke")
                .post(body)
                .build()
            http.newCall(req).execute().close()
        }
    }

    private fun fetchUserProfile(accessToken: String): DiscordUserProfile {
        val req = Request.Builder()
            .url("https://discord.com/api/v10/users/@me")
            .header("Authorization", "Bearer $accessToken")
            .get()
            .build()
        return http.newCall(req).execute().use { resp ->
            val raw = resp.body?.string().orEmpty()
            if (!resp.isSuccessful) {
                throw IllegalStateException("Failed to fetch Discord user profile (${resp.code})")
            }
            val user = json.decodeFromString<DiscordUserPayload>(raw)
            DiscordUserProfile(
                id = user.id,
                username = user.username,
                globalName = user.globalName,
                avatar = user.avatar,
                avatarUrl = DiscordUserProfile.computeAvatarUrl(user.id, user.avatar)
            )
        }
    }

    fun evaluateSessionLifecycle(
        summary: AuthSessionSummary,
        nowEpochMs: Long = System.currentTimeMillis()
    ): AuthConnectionState {
        if (summary.user == null) {
            return when (summary.state) {
                AuthConnectionState.AUTHENTICATING, AuthConnectionState.ERROR -> summary.state
                else -> AuthConnectionState.DISCONNECTED
            }
        }
        val exp = summary.expiresAtEpochMs ?: return summary.state
        val rem = exp - nowEpochMs
        return when {
            rem <= 0L -> AuthConnectionState.EXPIRED
            rem <= 600_000L -> AuthConnectionState.EXPIRING_SOON
            else -> AuthConnectionState.CONNECTED
        }
    }

    fun parseDeepLinkCallback(uri: Uri): Result<Pair<String, String>> = runCatching {
        require(uri.scheme == "jabaz" && uri.host == "oauth" && uri.path == "/callback") {
            "Unexpected OAuth callback URI scheme/path"
        }
        val err = uri.getQueryParameter("error")
        if (!err.isNullOrBlank()) {
            val desc = uri.getQueryParameter("error_description") ?: err
            throw IllegalStateException("Discord authorization denied: $desc")
        }
        val code = uri.getQueryParameter("code") ?: throw IllegalArgumentException("Missing OAuth code")
        val state = uri.getQueryParameter("state") ?: throw IllegalArgumentException("Missing OAuth state")
        code to state
    }
}
