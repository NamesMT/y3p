package app.y3p

import android.app.Activity
import android.content.Context
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import app.y3p.rust.finishFingerprint
import app.y3p.rust.fingerSecret
import app.y3p.rust.fingerprint
import app.y3p.rust.unlockWithFingerprint
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.spec.GCMParameterSpec
import kotlin.concurrent.thread

private const val STORE = "AndroidKeyStore"
private const val NONCE = 12

/** What came of the question. */
enum class Finger {
    DONE,

    /** The user closed it, or it did not know the finger. */
    NO,

    /** The fingers of this phone have changed since, or there is another password: only the password opens it. */
    OVER,
    FAILED,
}

/** Whether this phone has a fingerprint or face that is good enough to open a key. */
fun Context.hasFinger(): Boolean {
    val manager = getSystemService(BiometricManager::class.java) ?: return false
    val answer = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        manager.canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_STRONG)
    } else {
        @Suppress("DEPRECATION")
        manager.canAuthenticate()
    }
    return answer == BiometricManager.BIOMETRIC_SUCCESS
}

/**
 * Seals the secret of the new fingerprint with a key that the hardware gives only for one finger at a time. Rust has
 * checked the password before: see `start_fingerprint` there.
 */
fun Activity.addFinger(vault: String, done: (Finger) -> Unit) {
    val cipher = runCatching { cipher().apply { init(Cipher.ENCRYPT_MODE, newKey(vault)) } }
        .getOrElse { return done(Finger.FAILED) }
    ask(inChosenLanguage().getString(R.string.native_fingerAdd), null, cipher, done) {
        finishFingerprint(it.iv + it.doFinal(fingerSecret()))
    }
}

/** Opens the vault. */
fun Activity.unlockWithFinger(vault: String, title: String, done: (Finger) -> Unit) = openWithFinger(
    vault, title, null, done,
) { unlockWithFingerprint(vault, it) }

/** Gives the secret of the vault to `use`, which is not on the main thread. */
fun Activity.openWithFinger(vault: String, title: String, about: String?, done: (Finger) -> Unit, use: (ByteArray) -> Unit) {
    val sealed = runCatching { fingerprint(vault) }.getOrNull() ?: return done(Finger.OVER)
    val cipher = try {
        val key = KeyStore.getInstance(STORE).apply { load(null) }.getKey(vault, null) ?: return done(Finger.OVER)
        cipher().apply { init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed, 0, NONCE)) }
    } catch (_: KeyPermanentlyInvalidatedException) {
        return done(Finger.OVER)
    } catch (_: Exception) {
        return done(Finger.FAILED)
    }
    ask(title, about, cipher, done) { use(it.doFinal(sealed, NONCE, sealed.size - NONCE)) }
}

fun forgetFinger(vault: String) {
    runCatching { KeyStore.getInstance(STORE).apply { load(null) }.deleteEntry(vault) }
}

private fun cipher() = Cipher.getInstance("AES/GCM/NoPadding")

private fun newKey(vault: String) = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).run {
    val purpose = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
    val spec = KeyGenParameterSpec.Builder(vault, purpose)
        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
        .setKeySize(256)
        .setUserAuthenticationRequired(true)
        // Nobody can add a finger of their own later.
        .setInvalidatedByBiometricEnrollment(true)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        spec.setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
    }
    init(spec.build())
    generateKey()
}

private fun Activity.ask(
    title: String, about: String?, cipher: Cipher, done: (Finger) -> Unit, use: (Cipher) -> Unit,
) {
    val prompt = BiometricPrompt.Builder(this).setTitle(title)
        .setNegativeButton(inChosenLanguage().getString(R.string.common_usePassword), mainExecutor) { _, _ -> done(Finger.NO) }
        // A face alone must not open it while somebody only looks at the phone.
        .setConfirmationRequired(true)
    about?.let(prompt::setDescription)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        prompt.setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG)
    }
    val answer = object : BiometricPrompt.AuthenticationCallback() {
        override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
            thread {
                val used = runCatching { use(result.cryptoObject!!.cipher!!) }
                runOnUiThread { done(if (used.isSuccess) Finger.DONE else Finger.OVER) }
            }
        }

        override fun onAuthenticationError(code: Int, text: CharSequence) = done(Finger.NO)
    }
    prompt.build().authenticate(BiometricPrompt.CryptoObject(cipher), CancellationSignal(), mainExecutor, answer)
}
