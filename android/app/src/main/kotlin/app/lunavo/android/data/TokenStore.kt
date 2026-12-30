package app.lunavo.android.data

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
 * Токен Яндекса на диске — зашифрован ключом из Android Keystore: ключ не покидает устройство,
 * поэтому файл настроек без этого телефона бесполезен.
 */
class TokenStore(context: Context) {
    private val prefs = context.getSharedPreferences("session", Context.MODE_PRIVATE)

    fun load(): String? {
        val blob = prefs.getString(KEY, null) ?: return null
        return runCatching {
            val data = Base64.decode(blob, Base64.NO_WRAP)
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, secretKey(), GCMParameterSpec(128, data, 0, IV_SIZE))
            String(cipher.doFinal(data, IV_SIZE, data.size - IV_SIZE))
        }.getOrNull()
    }

    fun encrypted(token: String): String {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, secretKey())
        val blob = cipher.iv + cipher.doFinal(token.toByteArray())
        return Base64.encodeToString(blob, Base64.NO_WRAP)
    }

    fun clear() {
        prefs.edit().remove(KEY).remove(ACCOUNT).apply()
    }

    /** Сведения об аккаунте с прошлого входа (не секрет): с ними приложение открывается и без сети. */
    val account: String? get() = prefs.getString(ACCOUNT, null)

    /** The token and its owner become visible as one change, on the main thread. */
    fun commitAccount(account: String, encryptedToken: String?) {
        val edit = prefs.edit().putString(ACCOUNT, account)
        if (encryptedToken != null) edit.putString(KEY, encryptedToken)
        edit.apply()
    }

    private fun secretKey(): SecretKey {
        val keyStore = KeyStore.getInstance(PROVIDER).apply { load(null) }
        (keyStore.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER).apply { init(spec) }.generateKey()
    }

    private companion object {
        const val KEY = "token"
        const val ACCOUNT = "account"
        const val ALIAS = "lunavo.token"
        const val PROVIDER = "AndroidKeyStore"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_SIZE = 12
    }
}
