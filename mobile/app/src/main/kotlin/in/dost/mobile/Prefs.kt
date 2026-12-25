package `in`.dost.mobile

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import org.json.JSONObject

/** The settings. The API key is encrypted with a key that never leaves the secure hardware of the phone. */
class Prefs(private val context: Context) {
    private val file = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    val hasKey get() = apiKey().isNotEmpty()
    val language get() = file.getString("language", null)
    /** The bird of ui/birds.js. Its voice changes with the language. */
    val mascot get() = file.getString("mascot", null)

    fun save(apiKey: String?, language: String, mascot: String) {
        file.edit().apply {
            if (!apiKey.isNullOrEmpty()) putString("key", lock(apiKey))
            putString("language", language)
            putString("mascot", mascot)
        }.apply()
    }

    /** Only the debug build can talk to another server than Sarvam, for the tests. */
    fun setTestServer(url: String) = file.edit().putString("apiBase", url).apply()

    fun config() = JSONObject().apply {
        put("folder", context.filesDir.path)
        put("apiKey", apiKey())
        language?.let { put("language", it) }
        mascot?.let { put("mascot", it) }
        if (BuildConfig.DEBUG) file.getString("apiBase", null)?.let { put("apiBase", it) }
    }

    private fun secret(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
    }

    private fun lock(text: String): String {
        val cipher = Cipher.getInstance(CIPHER).apply { init(Cipher.ENCRYPT_MODE, secret()) }
        return Base64.encodeToString(cipher.iv + cipher.doFinal(text.toByteArray()), Base64.NO_WRAP)
    }

    /** Empty when there is no key, or when the phone cannot open it any more. Then Dost asks for it again. */
    private fun apiKey(): String {
        val saved = file.getString("key", null) ?: return ""
        return runCatching {
            val bytes = Base64.decode(saved, Base64.NO_WRAP)
            val cipher = Cipher.getInstance(CIPHER).apply { init(Cipher.DECRYPT_MODE, secret(), GCMParameterSpec(128, bytes, 0, IV)) }
            String(cipher.doFinal(bytes, IV, bytes.size - IV))
        }.getOrDefault("")
    }

    private companion object {
        const val ALIAS = "dost-api-key"
        const val CIPHER = "AES/GCM/NoPadding"
        const val IV = 12
    }
}
