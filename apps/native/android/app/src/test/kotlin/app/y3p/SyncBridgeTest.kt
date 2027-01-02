package app.y3p

import app.y3p.rust.HttpFail
import app.y3p.rust.HttpHeader
import app.y3p.rust.HttpOutcome
import app.y3p.rust.HttpRequest
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class SyncBridgeTest {
    private data class Incoming(
        val method: String,
        val path: String,
        val headers: Map<String, String>,
        val body: ByteArray,
    )

    private fun readRequest(socket: Socket): Incoming? {
        val input = BufferedInputStream(socket.getInputStream())
        val lineBuf = ByteArrayOutputStream()
        fun readLine(): String? {
            lineBuf.reset()
            var prev = -1
            while (true) {
                val b = input.read()
                if (b == -1) return if (lineBuf.size() == 0) null else lineBuf.toString("ISO_8859_1")
                if (b == '\n'.code) {
                    val bytes = lineBuf.toByteArray()
                    val end = if (prev == '\r'.code && bytes.isNotEmpty()) bytes.size - 1 else bytes.size
                    return String(bytes, 0, end, Charsets.ISO_8859_1)
                }
                lineBuf.write(b)
                prev = b
            }
        }
        val requestLine = readLine() ?: return null
        val parts = requestLine.split(' ')
        if (parts.size < 2) return null
        val headers = linkedMapOf<String, String>()
        while (true) {
            val line = readLine() ?: break
            if (line.isEmpty()) break
            val colon = line.indexOf(':')
            if (colon > 0) {
                headers[line.substring(0, colon).trim().lowercase()] = line.substring(colon + 1).trim()
            }
        }
        val length = headers["content-length"]?.toIntOrNull() ?: 0
        val body = ByteArray(length)
        var offset = 0
        while (offset < length) {
            val read = input.read(body, offset, length - offset)
            if (read <= 0) break
            offset += read
        }
        return Incoming(parts[0], parts[1], headers, body.copyOf(offset))
    }

    private fun writeResponse(
        socket: Socket,
        status: Int,
        reason: String,
        headers: List<Pair<String, String>> = emptyList(),
        body: ByteArray = ByteArray(0),
    ) {
        val out = socket.getOutputStream()
        val head = buildString {
            append("HTTP/1.1 ").append(status).append(' ').append(reason).append("\r\n")
            append("Content-Length: ").append(body.size).append("\r\n")
            append("Connection: close\r\n")
            for ((k, v) in headers) append(k).append(": ").append(v).append("\r\n")
            append("\r\n")
        }
        out.write(head.toByteArray(Charsets.ISO_8859_1))
        if (body.isNotEmpty()) out.write(body)
        out.flush()
    }

    private fun withServer(handler: (Socket, Incoming) -> Unit, block: (String) -> Unit) {
        val server = ServerSocket(0, 16, InetAddress.getByName("127.0.0.1"))
        val pool = Executors.newCachedThreadPool()
        val accept = thread {
            while (!server.isClosed) {
                val socket = runCatching { server.accept() }.getOrNull() ?: break
                pool.execute {
                    socket.use { sock ->
                        val incoming = readRequest(sock) ?: return@use
                        runCatching { handler(sock, incoming) }
                    }
                }
            }
        }
        try {
            block("http://127.0.0.1:${server.localPort}")
        } finally {
            runCatching { server.close() }
            pool.shutdownNow()
            accept.join(1_000)
        }
    }

    private fun req(
        method: String,
        url: String,
        headers: List<HttpHeader> = emptyList(),
        body: ByteArray = ByteArray(0),
        most: ULong = 4096UL,
        waitMs: ULong = 5_000UL,
        longestMs: ULong = 10_000UL,
        token: ULong = 1UL,
    ) = HttpRequest(method, url, headers, body, most, waitMs, longestMs, token)

    @Test
    fun `round trips methods headers and bodies without following redirects`() {
        withServer({ socket, incoming ->
            when (incoming.path) {
                "/echo" -> {
                    val header = incoming.headers["x-test"] ?: ""
                    val reply = "${incoming.method}:$header:${incoming.body.decodeToString()}".encodeToByteArray()
                    writeResponse(socket, 200, "OK", listOf("X-Reply" to "ok"), reply)
                }
                "/redirect" -> writeResponse(socket, 302, "Found", listOf("Location" to "/echo"))
                "/error" -> writeResponse(socket, 409, "Conflict", body = "conflict-body".encodeToByteArray())
                "/long" -> writeResponse(socket, 200, "OK", body = ByteArray(100) { (it % 10).toByte() })
                else -> writeResponse(socket, 404, "Not Found")
            }
        }) { base ->
            val bridge = AndroidHttpBridge()

            for (method in listOf("GET", "DELETE")) {
                val out = bridge.send(req(method, "$base/echo", listOf(HttpHeader("X-Test", "hi")), token = 1UL))
                val answer = (out as HttpOutcome.Answer).v1
                assertEquals(200.toUShort(), answer.status)
                assertEquals("$method:hi:", answer.body.decodeToString())
                assertTrue(answer.headers.any { it.name.equals("X-Reply", ignoreCase = true) && it.value == "ok" })
            }

            for (method in listOf("PUT", "POST")) {
                val out = bridge.send(
                    req(method, "$base/echo", listOf(HttpHeader("X-Test", "v")), "hello".encodeToByteArray(), token = 2UL),
                )
                val answer = (out as HttpOutcome.Answer).v1
                assertEquals(200.toUShort(), answer.status)
                assertEquals("$method:v:hello", answer.body.decodeToString())
            }

            val redirect = (bridge.send(req("GET", "$base/redirect", token = 3UL)) as HttpOutcome.Answer).v1
            assertEquals(302.toUShort(), redirect.status)

            val conflict = (bridge.send(req("GET", "$base/error", token = 4UL)) as HttpOutcome.Answer).v1
            assertEquals(409.toUShort(), conflict.status)
            assertEquals("conflict-body", conflict.body.decodeToString())

            val truncated = (bridge.send(req("GET", "$base/long", most = 12UL, token = 5UL)) as HttpOutcome.Answer).v1
            assertEquals(200.toUShort(), truncated.status)
            assertEquals(12, truncated.body.size)
        }
    }

    @Test
    fun `cancel interrupts a hanging request and returns Stopped`() {
        val entered = CountDownLatch(1)
        val release = CountDownLatch(1)
        withServer({ socket, _ ->
            entered.countDown()
            release.await(5, TimeUnit.SECONDS)
            runCatching { writeResponse(socket, 200, "OK") }
        }) { base ->
            val bridge = AndroidHttpBridge()
            var outcome: HttpOutcome? = null
            val worker = thread {
                outcome = bridge.send(req("GET", "$base/hang", waitMs = 10_000UL, token = 42UL))
            }
            assertTrue(entered.await(5, TimeUnit.SECONDS))
            bridge.cancel(42UL)
            worker.join(3_000)
            release.countDown()
            assertTrue(!worker.isAlive)
            assertEquals(HttpFail.STOPPED, (outcome as HttpOutcome.Fail).v1)
        }
    }

    @Test
    fun `rejects CRLF headers and sends generic user agent`() {
        var seenAgent: String? = null
        withServer({ socket, incoming ->
            seenAgent = incoming.headers["user-agent"]
            writeResponse(socket, 200, "OK", body = "ok".encodeToByteArray())
        }) { base ->
            val bridge = AndroidHttpBridge()
            val bad = bridge.send(req("GET", "$base/ok", listOf(HttpHeader("X-Bad", "a\r\nb")), token = 60UL))
            assertEquals(HttpFail.OFFLINE, (bad as HttpOutcome.Fail).v1)

            val good = bridge.send(req("GET", "$base/ok", token = 61UL))
            assertEquals(200.toUShort(), (good as HttpOutcome.Answer).v1.status)
            assertEquals("y3p", seenAgent)
        }
    }

    @Test
    fun `returns Slow on trickle response exceeding longestMs`() {
        withServer({ socket, _ ->
            val out = socket.getOutputStream()
            out.write("HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n".toByteArray(Charsets.ISO_8859_1))
            out.flush()
            repeat(10) {
                Thread.sleep(250)
                runCatching {
                    out.write(ByteArray(1) { 'x'.code.toByte() })
                    out.flush()
                }
            }
        }) { base ->
            val bridge = AndroidHttpBridge()
            val out = bridge.send(req("GET", "$base/trickle", waitMs = 5_000UL, longestMs = 1_000UL, token = 70UL))
            assertEquals(HttpFail.SLOW, (out as HttpOutcome.Fail).v1)
        }
    }
}
