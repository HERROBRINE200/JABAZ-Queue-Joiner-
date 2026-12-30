package com.jabaz.queuejoiner.security

import com.jabaz.queuejoiner.shared.models.AppSettings
import com.jabaz.queuejoiner.shared.models.JabazConstants
import java.net.URI

object InputValidators {
    private val snowflakeRegex = Regex("^[0-9]{17,20}$")
    private val bearerRegex = Regex("(?i)\\b(Bearer|Bot)\\s+[A-Za-z0-9._\\-]{8,}")
    private val querySecretRegex = Regex("(?i)(access_token|refresh_token|code|code_verifier|client_secret|token)=([^&\\s]+)")
    private val jsonSecretRegex = Regex("(?i)(\"(?:access_token|refresh_token|bot_token|client_secret|code_verifier|authorization|api_key)\"\\s*:\\s*\")([^\"]+)(\")")
    private val tokenShapeRegex = Regex("\\b[A-Za-z0-9_\\-]{20,}\\.[A-Za-z0-9_\\-]{5,}\\.[A-Za-z0-9_\\-]{20,}\\b")

    fun isValidSnowflake(id: String): Boolean = snowflakeRegex.matches(id.trim())

    fun clampCpsTarget(target: Int): Int =
        target.coerceIn(JabazConstants.MIN_CPS_TARGET, JabazConstants.MAX_CPS_TARGET)

    fun validateRedirectUri(uri: String): Result<String> {
        val trimmed = uri.trim()
        return runCatching {
            val parsed = URI(trimmed)
            if (parsed.scheme == "jabaz" && parsed.host == "oauth" && parsed.path == "/callback") {
                trimmed
            } else {
                throw IllegalArgumentException("Android OAuth2 redirect URI must be jabaz://oauth/callback")
            }
        }
    }

    fun validateDestinationUrl(
        raw: String,
        allowedDomains: List<String>,
        requireAllowlist: Boolean
    ): Result<String> {
        val trimmed = raw.trim()
        return runCatching {
            val parsed = URI(trimmed)
            if (!parsed.userInfo.isNullOrEmpty()) {
                throw IllegalArgumentException("Embedded credentials in URLs are prohibited")
            }
            val host = parsed.host?.lowercase()
                ?: throw IllegalArgumentException("URL host is missing")
            val isLocalTest = parsed.scheme == "http" && (host == "127.0.0.1" || host == "localhost")
            if (parsed.scheme != "https" && !isLocalTest) {
                throw IllegalArgumentException("Only HTTPS official URLs are permitted")
            }
            if (allowedDomains.isNotEmpty() || requireAllowlist) {
                val allowed = allowedDomains.any { dom ->
                    val clean = dom.trim().lowercase()
                    clean.isNotEmpty() && (host == clean || host.endsWith(".$clean"))
                }
                if (!allowed) {
                    throw IllegalArgumentException("Host '$host' is not in the allowed domain list")
                }
            }
            parsed.toString()
        }
    }

    fun validateSettings(settings: AppSettings): Result<Unit> = runCatching {
        if (settings.discordClientId.isNotBlank() && !isValidSnowflake(settings.discordClientId)) {
            throw IllegalArgumentException("Discord Client ID must be a 17-20 digit Snowflake")
        }
        validateRedirectUri(settings.oauthRedirectUri).getOrThrow()
        if (settings.cpsTarget !in JabazConstants.MIN_CPS_TARGET..JabazConstants.MAX_CPS_TARGET) {
            throw IllegalArgumentException("CPS target must be between 1 and 1000")
        }
        if (settings.batterySaverPollingMinutes < JabazConstants.MIN_WORKMANAGER_POLL_MINUTES) {
            throw IllegalArgumentException("Android WorkManager polling interval must be >= 15 minutes")
        }
        if (settings.autoJoin.cooldownSeconds !in 1..3600) {
            throw IllegalArgumentException("Cooldown must be between 1 and 3600 seconds")
        }
        if (settings.monitor.guildId.isNotBlank() && !isValidSnowflake(settings.monitor.guildId)) {
            throw IllegalArgumentException("Guild ID must be a valid Snowflake")
        }
        if (settings.monitor.channelId.isNotBlank() && !isValidSnowflake(settings.monitor.channelId)) {
            throw IllegalArgumentException("Channel ID must be a valid Snowflake")
        }
        if (settings.monitor.relayBaseUrl.isNotBlank()) {
            validateDestinationUrl(settings.monitor.relayBaseUrl, emptyList(), false).getOrThrow()
        }
    }

    fun redactSecrets(input: String): String {
        val s1 = bearerRegex.replace(input) { "${it.groupValues[1]} [REDACTED]" }
        val s2 = querySecretRegex.replace(s1) { "${it.groupValues[1]}=[REDACTED]" }
        val s3 = jsonSecretRegex.replace(s2) { "${it.groupValues[1]}[REDACTED]${it.groupValues[3]}" }
        return tokenShapeRegex.replace(s3, "[REDACTED_TOKEN]")
    }
}
