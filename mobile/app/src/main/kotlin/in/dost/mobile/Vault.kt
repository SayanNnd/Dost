package `in`.dost.mobile

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Locks the API key and the token of GitHub with a key that never leaves the secure hardware of the phone.
 * The engine calls it from its own thread: crates/android/src/jni.rs. Null means that it did not work, and then Dost asks for the key again.
 */
object Vault {
    private const val ALIAS = "dost-vault"
    private const val CIPHER = "AES/GCM/NoPadding"
    private const val IV = 12

    private fun secret(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
    }

    @JvmStatic fun lock(text: ByteArray): ByteArray? = runCatching {
        val cipher = Cipher.getInstance(CIPHER).apply { init(Cipher.ENCRYPT_MODE, secret()) }
        cipher.iv + cipher.doFinal(text)
    }.getOrNull()

    @JvmStatic fun open(bytes: ByteArray): ByteArray? = runCatching {
        val cipher = Cipher.getInstance(CIPHER).apply { init(Cipher.DECRYPT_MODE, secret(), GCMParameterSpec(128, bytes, 0, IV)) }
        cipher.doFinal(bytes, IV, bytes.size - IV)
    }.getOrNull()
}
