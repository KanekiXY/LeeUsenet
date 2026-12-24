package com.cinebridge.app.data

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * API keys never touch plain SharedPreferences. Values are sealed with an
 * AES/GCM key held by the Android Keystore and never leave this device.
 */
class SecretVault(context: Context) {
    private val keyStore: KeyStore? = runCatching {
        KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    }.getOrNull()

    @Synchronized
    private fun secretKey(): SecretKey? {
        val store = keyStore ?: return null
        val existing = runCatching { store.getKey(ALIAS, null) as? SecretKey }.getOrNull()
        if (existing != null) return existing
        return runCatching {
            val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
            generator.init(
                KeyGenParameterSpec.Builder(
                    ALIAS,
                    KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
                )
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(256)
                    .build(),
            )
            generator.generateKey()
        }.getOrNull()
    }

    fun encrypt(plain: String): String {
        if (plain.isBlank()) return ""
        val key = secretKey() ?: return ""
        return runCatching {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, key)
            val iv = cipher.iv
            val encrypted = cipher.doFinal(plain.toByteArray(Charsets.UTF_8))
            val ivText = Base64.encodeToString(iv, Base64.NO_WRAP)
            val body = Base64.encodeToString(encrypted, Base64.NO_WRAP)
            "v1:$ivText:$body"
        }.getOrDefault("")
    }

    fun decrypt(sealed: String): String {
        if (sealed.isBlank()) return ""
        if (!sealed.startsWith("v1:")) return ""
        val key = secretKey() ?: return ""
        return runCatching {
            val parts = sealed.split(':', limit = 3)
            if (parts.size != 3) return@runCatching ""
            val iv = Base64.decode(parts[1], Base64.NO_WRAP)
            val payload = Base64.decode(parts[2], Base64.NO_WRAP)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, iv))
            String(cipher.doFinal(payload), Charsets.UTF_8)
        }.getOrDefault("")
    }

    private companion object {
        const val ALIAS = "cinebridge.secrets.v1"
    }
}
