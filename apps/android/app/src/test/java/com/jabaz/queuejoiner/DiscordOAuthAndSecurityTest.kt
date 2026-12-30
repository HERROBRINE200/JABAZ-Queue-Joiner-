package com.jabaz.queuejoiner

import com.jabaz.queuejoiner.auth.OAuthStateValidator
import com.jabaz.queuejoiner.security.AndroidVaultSecrets
import com.jabaz.queuejoiner.security.InMemoryBacking
import com.jabaz.queuejoiner.security.InputValidators
import com.jabaz.queuejoiner.security.SecureCredentialStore
import com.jabaz.queuejoiner.security.SoftwareAesGcmCipher
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import javax.crypto.AEADBadTagException

class DiscordOAuthAndSecurityTest {

    @Test
    fun oauthStateValidationBlocksCsrfReplayAndExpiry() {
        val validator = OAuthStateValidator()
        val now = 1_700_000_000_000L
        val redirect = "jabaz://oauth/callback"

        val (challenge, url) = validator.createChallenge(
            clientId = "123456789012345678",
            redirectUri = redirect,
            scopes = listOf("identify", "messages.read"),
            nowEpochMs = now
        )

        assertTrue(url.contains("code_challenge_method=S256"))
        assertEquals(listOf("identify"), challenge.scopes)
        assertEquals(OAuthStateValidator.computePkceS256(challenge.codeVerifier), challenge.codeChallenge)

        // CSRF mismatch rejected
        assertThrows(SecurityException::class.java) {
            validator.validateAndConsume("forged-state", redirect, now + 1_000L)
        }

        // Redirect mismatch rejected
        assertThrows(SecurityException::class.java) {
            validator.validateAndConsume(challenge.state, "jabaz://evil/steal", now + 1_000L)
        }

        // Valid state succeeds once
        val consumed = validator.validateAndConsume(challenge.state, redirect, now + 5_000L)
        assertEquals(challenge.codeVerifier, consumed.codeVerifier)

        // Replay blocked
        assertThrows(SecurityException::class.java) {
            validator.validateAndConsume(challenge.state, redirect, now + 6_000L)
        }

        // Expired state blocked
        val (expChallenge, _) = validator.createChallenge("123456789012345678", redirect, nowEpochMs = now)
        assertThrows(SecurityException::class.java) {
            validator.validateAndConsume(expChallenge.state, redirect, now + 305_000L)
        }
    }

    @Test
    fun encryptedStoreEncryptsSecretsAndDetectsTampering() {
        val backing = InMemoryBacking()
        val cipher = SoftwareAesGcmCipher()
        val store = SecureCredentialStore(cipher, backing)

        val secrets = AndroidVaultSecrets(
            oauthAccessToken = "oauth_secret_access_12345",
            oauthRefreshToken = "oauth_secret_refresh_67890",
            operatorApiToken = "operator_token_xyz",
            relayApiKey = "relay_api_key_abc"
        )
        store.save(secrets)

        // Ciphertext on backing store must not leak any plaintext secret
        val snapshot = backing.rawSnapshot().values.joinToString()
        assertFalse(snapshot.contains("oauth_secret_access_12345"))
        assertFalse(snapshot.contains("oauth_secret_refresh_67890"))
        assertFalse(snapshot.contains("operator_token_xyz"))

        assertEquals(secrets, store.load())

        // Corrupting ciphertext byte must fail AES-GCM authentication tag
        val key = backing.rawSnapshot().keys.first()
        val parts = backing.rawSnapshot()[key]!!.split(".", limit = 2)
        val ctBytes = java.util.Base64.getDecoder().decode(parts[1])
        ctBytes[0] = (ctBytes[0].toInt() xor 0xFF).toByte()
        backing.putString(key, "${parts[0]}.${java.util.Base64.getEncoder().encodeToString(ctBytes)}")
        assertThrows(AEADBadTagException::class.java) {
            store.load()
        }
    }

    @Test
    fun inputValidatorsAndSecretRedactionWork() {
        assertTrue(InputValidators.isValidSnowflake("123456789012345678"))
        assertFalse(InputValidators.isValidSnowflake("abc123"))
        assertTrue(InputValidators.validateDestinationUrl("https://queue.jabaz.io/open", listOf("jabaz.io"), true).isSuccess)
        assertTrue(InputValidators.validateDestinationUrl("javascript:alert(1)", emptyList(), false).isFailure)
        assertTrue(InputValidators.validateDestinationUrl("https://evil.org/join", listOf("jabaz.io"), true).isFailure)

        val redacted = InputValidators.redactSecrets("Auth failed: Bearer secretBearer999 ?code=mycode123")
        assertFalse(redacted.contains("secretBearer999"))
        assertFalse(redacted.contains("mycode123"))
        assertTrue(redacted.contains("[REDACTED]"))
    }
}
