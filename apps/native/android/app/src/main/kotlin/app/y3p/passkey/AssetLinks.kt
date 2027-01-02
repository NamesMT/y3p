package app.y3p.passkey

import app.y3p.read.readBounded
import java.net.URL
import javax.net.ssl.HttpsURLConnection

private const val MAX_ASSET_LINKS_BYTES = 1024 * 1024
private val VALID_LABEL = Regex("^[a-z0-9_-]+$")

/**
 * Fetches `https://<rpId>/.well-known/assetlinks.json` without following redirects.
 * Returns `null` on invalid host, network error, redirect, non-200 status, or oversized response.
 */
internal fun fetchAssetLinks(rpId: String): ByteArray? {
    if (rpId.length > 253 || !rpId.contains('.') || rpId.split('.').any { it.isEmpty() || !VALID_LABEL.matches(it) }) {
        return null
    }
    val url = runCatching { URL("https://$rpId/.well-known/assetlinks.json") }.getOrNull() ?: return null
    val connection = (runCatching { url.openConnection() as? HttpsURLConnection }.getOrNull()) ?: return null
    return try {
        connection.instanceFollowRedirects = false
        connection.connectTimeout = 5000
        connection.readTimeout = 5000
        connection.useCaches = false
        connection.requestMethod = "GET"
        if (connection.responseCode != HttpsURLConnection.HTTP_OK) return null
        connection.inputStream.use { readBounded(it, MAX_ASSET_LINKS_BYTES) }
    } catch (_: Exception) {
        null
    } finally {
        connection.disconnect()
    }
}
