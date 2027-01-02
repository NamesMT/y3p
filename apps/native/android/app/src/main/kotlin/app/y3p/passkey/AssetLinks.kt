package app.y3p.passkey

import app.y3p.read.readBounded
import java.net.URL
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import javax.net.ssl.HttpsURLConnection

private const val MAX_ASSET_LINKS_BYTES = 1024 * 1024
private const val TOTAL_TIMEOUT_MS = 10_000L
private val VALID_LABEL = Regex("^[a-z0-9_-]+$")
private val assetLinksTimers = Executors.newSingleThreadScheduledExecutor { task ->
    Thread(task, "y3p-asset-links-timeout").apply { isDaemon = true }
}

/**
 * Fetches `https://<rpId>/.well-known/assetlinks.json` without following redirects.
 * Returns `null` on invalid host, network error, redirect, non-200 status, timeout, or oversized response.
 */
internal fun fetchAssetLinks(rpId: String): ByteArray? {
    if (rpId.length > 253 || !rpId.contains('.') || rpId.split('.').any { it.isEmpty() || !VALID_LABEL.matches(it) }) {
        return null
    }
    val url = runCatching { URL("https://$rpId/.well-known/assetlinks.json") }.getOrNull() ?: return null
    val connection = (runCatching { url.openConnection() as? HttpsURLConnection }.getOrNull()) ?: return null
    val timedOut = AtomicBoolean(false)
    val deadline = assetLinksTimers.schedule(
        {
            timedOut.set(true)
            runCatching { connection.disconnect() }
        },
        TOTAL_TIMEOUT_MS,
        TimeUnit.MILLISECONDS,
    )
    return try {
        connection.instanceFollowRedirects = false
        connection.connectTimeout = 5000
        connection.readTimeout = 5000
        connection.useCaches = false
        connection.requestMethod = "GET"
        if (connection.responseCode != HttpsURLConnection.HTTP_OK) return null
        val bytes = connection.inputStream.use { readBounded(it, MAX_ASSET_LINKS_BYTES) }
        if (timedOut.get()) null else bytes
    } catch (_: Exception) {
        null
    } finally {
        deadline.cancel(false)
        connection.disconnect()
    }
}
