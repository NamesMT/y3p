package app.y3p.fill

import android.content.Context
import android.content.pm.PackageManager

/** The browsers that are believed, each with the SHA-256 of the certificates that it is signed with. */
private val known = mapOf(
    "com.android.chrome" to listOf("f0fd6c5b410f25cb25c3b53346c8972fae30f8ee7411df910480ad6b2d60db83"),
)

/** Any app can take the name of a browser, but not its certificate. */
fun Context.isBrowser(name: String): Boolean = known[name].orEmpty().any { certificate ->
    packageManager.hasSigningCertificate(name, certificate.hexToByteArray(), PackageManager.CERT_INPUT_SHA256)
}
