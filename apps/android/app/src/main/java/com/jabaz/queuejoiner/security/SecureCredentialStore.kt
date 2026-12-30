package com.jabaz.queuejoiner.security

import android.content.Context
import android.content.SharedPreferences
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.util.Base64

@Serializable
data class AndroidVaultSecrets(
    val oauthAccessToken: String? = null,
    val oauthRefreshToken: String? = null,
    val operatorApiToken: String? = null,
    val relayApiKey: String? = null
)

interface KeyValueStorage {
    fun getString(key: String): String?
    fun putString(key: String, value: String)
    fun remove(key: String)
}

class SharedPrefsBacking(private val prefs: SharedPreferences) : KeyValueStorage {
    override fun getString(key: String): String? = prefs.getString(key, null)
    override fun putString(key: String, value: String) {
        prefs.edit().putString(key, value).apply()
    }
    override fun remove(key: String) {
        prefs.edit().remove(key).apply()
    }
}

class InMemoryBacking : KeyValueStorage {
    private val map = LinkedHashMap<String, String>()
    override fun getString(key: String): String? = map[key]
    override fun putString(key: String, value: String) {
        map[key] = value
    }
    override fun remove(key: String) {
        map.remove(key)
    }
    fun rawSnapshot(): Map<String, String> = map.toMap()
}

class SecureCredentialStore(
    private val cipher: KeyCipher,
    private val backing: KeyValueStorage
) {
    private val json = Json { ignoreUnknownKeys = true }

    companion object {
        private const val VAULT_ENTRY_KEY = "jabaz_encrypted_secrets_v1"

        fun create(context: Context): SecureCredentialStore {
            val prefs = context.getSharedPreferences("jabaz_secure_vault", Context.MODE_PRIVATE)
            return SecureCredentialStore(
                cipher = AndroidKeyStoreCipher(),
                backing = SharedPrefsBacking(prefs)
            )
        }
    }

    val backendDescription: String
        get() = cipher.backendName

    fun load(): AndroidVaultSecrets {
        val raw = backing.getString(VAULT_ENTRY_KEY) ?: return AndroidVaultSecrets()
        val parts = raw.split(".", limit = 2)
        if (parts.size != 2) {
            throw IllegalStateException("Corrupted encrypted vault entry format")
        }
        val iv = Base64.getDecoder().decode(parts[0])
        val ct = Base64.getDecoder().decode(parts[1])
        val plainBytes = cipher.decrypt(EncryptedPayload(iv, ct))
        return try {
            json.decodeFromString<AndroidVaultSecrets>(plainBytes.decodeToString())
        } finally {
            plainBytes.fill(0)
        }
    }

    fun save(secrets: AndroidVaultSecrets) {
        val plainBytes = json.encodeToString(secrets).encodeToByteArray()
        try {
            val encrypted = cipher.encrypt(plainBytes)
            val ivB64 = Base64.getEncoder().encodeToString(encrypted.iv)
            val ctB64 = Base64.getEncoder().encodeToString(encrypted.ciphertext)
            backing.putString(VAULT_ENTRY_KEY, "$ivB64.$ctB64")
        } finally {
            plainBytes.fill(0)
        }
    }

    fun clear() {
        backing.remove(VAULT_ENTRY_KEY)
    }
}
