package app.y3p.passkey

import android.os.Build
import androidx.annotation.RequiresApi
import androidx.credentials.provider.CallingAppInfo
import app.y3p.fill.privilegedAllowlistJson
import app.y3p.rust.PasskeyCaller
import java.security.MessageDigest

internal sealed class CallerKind {
    data class Browser(val origin: String) : CallerKind()
    data object NativeApp : CallerKind()
    data object Refused : CallerKind()
}

/**
 * Classifies the calling app without making any network request.
 * If an app claims a web origin, it must match our release-only trusted browser allowlist.
 */
@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
internal fun inspectCaller(callingAppInfo: CallingAppInfo?): CallerKind {
    if (callingAppInfo == null) return CallerKind.Refused
    val signingInfo = callingAppInfo.signingInfo
    if (signingInfo.hasMultipleSigners()) return CallerKind.Refused
    if (signingInfo.apkContentsSigners.size != 1) return CallerKind.Refused
    if (callingAppInfo.isOriginPopulated()) {
        val origin = runCatching { callingAppInfo.getOrigin(privilegedAllowlistJson()) }.getOrNull()
        return if (origin != null) CallerKind.Browser(origin) else CallerKind.Refused
    }
    return CallerKind.NativeApp
}

/**
 * Resolves the caller after user selection. For native apps, fetches Digital Asset Links for [rpId]
 * and returns `null` when offline or when verification fails.
 */
@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
internal fun resolveCaller(
    callingAppInfo: CallingAppInfo,
    rpId: String,
    clientDataHash: ByteArray?,
): PasskeyCaller? = when (val kind = inspectCaller(callingAppInfo)) {
    is CallerKind.Browser -> PasskeyCaller.Browser(kind.origin, clientDataHash?.copyOf())
    CallerKind.NativeApp -> {
        val signingInfo = callingAppInfo.signingInfo
        val current = signingInfo.apkContentsSigners.singleOrNull() ?: return null
        val digest = MessageDigest.getInstance("SHA-256")
        val certBytes = digest.digest(current.toByteArray())
        val historySource = signingInfo.signingCertificateHistory?.takeIf { it.isNotEmpty() } ?: arrayOf(current)
        val history = historySource.map { MessageDigest.getInstance("SHA-256").digest(it.toByteArray()) }
        val assetLinks = fetchAssetLinks(rpId) ?: return null
        PasskeyCaller.App(
            `package` = callingAppInfo.packageName,
            certificate = certBytes,
            certificates = history,
            assetLinks = assetLinks,
        )
    }
    CallerKind.Refused -> null
}
