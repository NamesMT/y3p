package app.y3p

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import app.y3p.rust.HttpAnswer
import app.y3p.rust.HttpBridge
import app.y3p.rust.HttpFail
import app.y3p.rust.HttpHeader
import app.y3p.rust.HttpOutcome
import app.y3p.rust.HttpRequest
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.SocketTimeoutException
import java.net.URL
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit

/**
 * Sends sync HTTP requests for `y3p-sync` via `HttpURLConnection`.
 * Never follows redirects, stores cookies, or logs request URLs, headers, or bodies.
 */
internal class AndroidHttpBridge(private val context: Context? = null) : HttpBridge {
    private val active = ConcurrentHashMap<ULong, HttpURLConnection>()
    private val cancelled = ConcurrentHashMap.newKeySet<ULong>()
    private val timedOut = ConcurrentHashMap.newKeySet<ULong>()
    private val executor = Executors.newSingleThreadScheduledExecutor { task ->
        Thread(task, "y3p-http-control").apply { isDaemon = true }
    }

    override fun send(request: HttpRequest): HttpOutcome {
        val token = request.token
        if (token in cancelled) {
            cancelled.remove(token)
            return HttpOutcome.Fail(HttpFail.STOPPED)
        }
        val conn = runCatching { URL(request.url).openConnection() as HttpURLConnection }.getOrNull()
            ?: return HttpOutcome.Fail(HttpFail.OFFLINE)
        var timeoutTask: ScheduledFuture<*>? = null
        return try {
            conn.instanceFollowRedirects = false
            conn.useCaches = false
            val waitMs = request.waitMs.coerceIn(1_000UL, 300_000UL).toInt()
            conn.connectTimeout = waitMs
            conn.readTimeout = waitMs
            conn.requestMethod = request.method
            var hasAcceptEncoding = false
            var hasUserAgent = false
            for (header in request.headers) {
                if (hasControlChars(header.name) || hasControlChars(header.value)) {
                    return HttpOutcome.Fail(HttpFail.OFFLINE)
                }
                if (header.name.equals("accept-encoding", ignoreCase = true)) {
                    hasAcceptEncoding = true
                }
                if (header.name.equals("user-agent", ignoreCase = true)) {
                    hasUserAgent = true
                }
                conn.setRequestProperty(header.name, header.value)
            }
            if (!hasAcceptEncoding) {
                conn.setRequestProperty("Accept-Encoding", "identity")
            }
            if (!hasUserAgent) {
                conn.setRequestProperty("User-Agent", "y3p")
            }
            active[token] = conn
            if (token in cancelled) {
                return HttpOutcome.Fail(HttpFail.STOPPED)
            }
            val longestMs = request.longestMs.coerceIn(1_000UL, 600_000UL).toLong()
            timeoutTask = executor.schedule(
                {
                    timedOut.add(token)
                    active.remove(token)?.let { target -> runCatching { target.disconnect() } }
                },
                longestMs,
                TimeUnit.MILLISECONDS,
            )
            if (request.body.isNotEmpty() || request.method in setOf("PUT", "POST", "PATCH")) {
                conn.doOutput = true
                conn.setFixedLengthStreamingMode(request.body.size)
                conn.outputStream.use { output ->
                    if (request.body.isNotEmpty()) output.write(request.body)
                }
            }
            val status = conn.responseCode
            if (status < 0) {
                return when {
                    token in cancelled -> HttpOutcome.Fail(HttpFail.STOPPED)
                    token in timedOut -> HttpOutcome.Fail(HttpFail.SLOW)
                    else -> HttpOutcome.Fail(HttpFail.OFFLINE)
                }
            }
            val headers = buildList {
                for ((name, values) in conn.headerFields) {
                    if (name == null || values == null) continue
                    for (value in values) {
                        add(HttpHeader(name, value))
                    }
                }
            }
            val limit = request.most.coerceAtMost(Int.MAX_VALUE.toULong()).toInt()
            val body = if (status >= 400) {
                conn.errorStream?.use { readUpTo(it, limit) } ?: ByteArray(0)
            } else if (status == 204 || status == 304 || request.method == "HEAD") {
                ByteArray(0)
            } else {
                conn.inputStream.use { readUpTo(it, limit) }
            }
            when {
                token in cancelled -> HttpOutcome.Fail(HttpFail.STOPPED)
                token in timedOut -> HttpOutcome.Fail(HttpFail.SLOW)
                else -> HttpOutcome.Answer(HttpAnswer(status.toUShort(), headers, body))
            }
        } catch (error: SocketTimeoutException) {
            if (token in cancelled) HttpOutcome.Fail(HttpFail.STOPPED)
            else HttpOutcome.Fail(HttpFail.SLOW)
        } catch (_: Exception) {
            when {
                token in cancelled -> HttpOutcome.Fail(HttpFail.STOPPED)
                token in timedOut -> HttpOutcome.Fail(HttpFail.SLOW)
                else -> HttpOutcome.Fail(HttpFail.OFFLINE)
            }
        } finally {
            timeoutTask?.cancel(false)
            active.remove(token)
            cancelled.remove(token)
            timedOut.remove(token)
            runCatching { conn.disconnect() }
        }
    }

    override fun cancel(token: ULong) {
        if (token > 1024UL) {
            val cutoff = token - 1024UL
            cancelled.removeIf { it < cutoff }
        }
        cancelled.add(token)
        val conn = active.remove(token) ?: return
        executor.execute { runCatching { conn.disconnect() } }
    }

    override fun hasNetwork(): Boolean {
        val ctx = context ?: return true
        return runCatching {
            val connectivity = ctx.getSystemService(ConnectivityManager::class.java) ?: return@runCatching true
            val network = connectivity.activeNetwork ?: return@runCatching false
            val capabilities = connectivity.getNetworkCapabilities(network) ?: return@runCatching false
            capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
        }.getOrDefault(true)
    }
}

private fun hasControlChars(text: String): Boolean =
    text.any { it == '\r' || it == '\n' || it == '\u0000' }

private fun readUpTo(stream: InputStream, limit: Int): ByteArray {
    if (limit <= 0) return ByteArray(0)
    val out = ByteArrayOutputStream(minOf(limit, 8192))
    val chunk = ByteArray(minOf(limit, 8192))
    var remaining = limit
    while (remaining > 0) {
        val read = stream.read(chunk, 0, minOf(chunk.size, remaining))
        if (read <= 0) break
        out.write(chunk, 0, read)
        remaining -= read
    }
    return out.toByteArray()
}
