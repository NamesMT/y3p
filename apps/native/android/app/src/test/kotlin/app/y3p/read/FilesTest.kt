package app.y3p.read

import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class FilesTest {
    private val data = ByteArray(65537) { it.toByte() }

    @Test
    fun acceptsTheLimitAndRejectsOneByteMore() {
        assertContentEquals(data, readBounded(data.inputStream(), data.size))
        assertNull(readBounded(data.inputStream(), data.size - 1))
    }

    @Test
    fun verifiesEveryByteAndTheEndOfTheDocument() {
        assertTrue(matches(data.inputStream(), data))
        assertFalse(matches(data.inputStream(), data.copyOf(data.size - 1)))
        assertFalse(matches(data.inputStream(), data.copyOf(data.size + 1)))
        assertFalse(matches(data.inputStream(), data.copyOf().also { it[it.lastIndex] = 1 }))
    }
}
