package com.ylxy.rust

import android.content.Context
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyInfo
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec

/**
 * Real hardware-backed AndroidKeyStore envelope encryption for the 32-byte SQLite master key.
 *
 * The raw 32-byte database key is NEVER stored in SQLite or SharedPreferences in plaintext.
 * SharedPreferences stores only `(iv:ciphertext)` wrapped by the non-exportable KeyStore AES-256-GCM key.
 */
object KeyStoreBridge {
    private const val KEY_ALIAS = "ylxy_rust_master_kek_v2"
    private const val ANDROID_KEYSTORE = "AndroidKeyStore"
    private const val PREFS_NAME = "ylxy_secure_keystore_prefs"
    private const val PREF_WRAPPED_KEY = "wrapped_db_key_v2"

    private fun getOrCreateKek(): SecretKey {
        val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        (ks.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }

        val keyGen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        val spec = KeyGenParameterSpec.Builder(
            KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        keyGen.init(spec)
        return keyGen.generateKey()
    }

    /**
     * Unwraps the persisted 32-byte master key, or generates & wraps a fresh one.
     *
     * @return Triple(masterKeyBytes32, keyWasReset, keyBackend). If `keyWasReset` is true, Rust MUST wipe
     *         existing unreadable encrypted sessions so the user re-authenticates cleanly.
     */
    fun unwrapOrCreateMasterKey(context: Context): Triple<ByteArray, Boolean, String> {
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val wrapped = prefs.getString(PREF_WRAPPED_KEY, null)
        val kek = getOrCreateKek()
        val backend = detectKeyBackend(kek)

        if (!wrapped.isNullOrBlank()) {
            try {
                val parts = wrapped.split(":")
                if (parts.size == 2) {
                    val iv = Base64.decode(parts[0], Base64.NO_WRAP)
                    val ct = Base64.decode(parts[1], Base64.NO_WRAP)
                    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
                    cipher.init(Cipher.DECRYPT_MODE, kek, GCMParameterSpec(128, iv))
                    val raw = cipher.doFinal(ct)
                    if (raw.size == 32) {
                        return Triple(raw, false, backend)
                    }
                }
            } catch (_: Exception) {
                // Key corrupted or invalidated by OS lock-screen reset: rotate & force re-login.
            }
            val fresh = generateAndWrap(prefs, kek)
            return Triple(fresh, true, backend)
        }

        val fresh = generateAndWrap(prefs, kek)
        return Triple(fresh, false, backend)
    }

    private fun detectKeyBackend(key: SecretKey): String {
        return try {
            val factory = SecretKeyFactory.getInstance(key.algorithm, ANDROID_KEYSTORE)
            val info = factory.getKeySpec(key, KeyInfo::class.java) as KeyInfo
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                when (info.securityLevel) {
                    KeyProperties.SECURITY_LEVEL_STRONGBOX -> "android_keystore_strongbox"
                    KeyProperties.SECURITY_LEVEL_TRUSTED_ENVIRONMENT -> "android_keystore_tee"
                    KeyProperties.SECURITY_LEVEL_SOFTWARE -> "android_keystore_software"
                    else -> "android_keystore_unknown"
                }
            } else {
                @Suppress("DEPRECATION")
                if (info.isInsideSecureHardware) "android_keystore_tee" else "android_keystore_software"
            }
        } catch (_: Exception) {
            "android_keystore_unknown"
        }
    }

    private fun generateAndWrap(
        prefs: android.content.SharedPreferences,
        kek: SecretKey
    ): ByteArray {
        val raw = ByteArray(32)
        SecureRandom().nextBytes(raw)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, kek)
        val iv = Base64.encodeToString(cipher.iv, Base64.NO_WRAP)
        val ct = Base64.encodeToString(cipher.doFinal(raw), Base64.NO_WRAP)
        val ok = prefs.edit().putString(PREF_WRAPPED_KEY, "$iv:$ct").commit()
        if (!ok) {
            throw IllegalStateException("无法同步持久化加密主密钥")
        }
        return raw
    }
}
