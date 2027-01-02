package app.y3p.read

import java.io.ByteArrayOutputStream
import java.io.InputStream

internal fun readBounded(input: InputStream, limit: Int): ByteArray? {
    val all = ByteArrayOutputStream()
    val part = ByteArray(64 * 1024)
    while (true) {
        val count = input.read(part)
        if (count < 0) return all.toByteArray()
        if (count > limit - all.size()) return null
        all.write(part, 0, count)
    }
}

/** Check the entire document, including that nothing follows it. */
internal fun matches(input: InputStream, bytes: ByteArray): Boolean {
    val part = ByteArray(64 * 1024)
    try {
        var at = 0
        while (true) {
            val count = input.read(part)
            if (count < 0) return at == bytes.size
            if (count > bytes.size - at) return false
            for (i in 0 until count) if (bytes[at++] != part[i]) return false
        }
    } finally {
        part.fill(0)
    }
}
