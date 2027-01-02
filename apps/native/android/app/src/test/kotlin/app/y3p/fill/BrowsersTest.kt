package app.y3p.fill

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class BrowsersTest {
    private val sha256Pattern = Regex("^([0-9A-F]{2}:){31}[0-9A-F]{2}$")

    @Test
    fun `every fingerprint is 32 uppercase hex bytes`() {
        assertTrue(TRUSTED_BROWSERS.isNotEmpty())
        for ((pkg, certs) in TRUSTED_BROWSERS) {
            assertTrue(certs.isNotEmpty(), "$pkg has no certificates")
            for (cert in certs) {
                assertTrue(sha256Pattern.matches(cert), "$pkg has invalid fingerprint: $cert")
                assertEquals(32, cert.replace(":", "").hexToByteArray().size)
            }
        }
    }

    @Test
    fun `allowlist json includes every trusted browser and certificate`() {
        val json = privilegedAllowlistJson()
        assertTrue(json.startsWith("""{"apps":[""") && json.endsWith("]}"))
        for ((pkg, certs) in TRUSTED_BROWSERS) {
            assertTrue(json.contains(""""package_name":"$pkg""""), "missing $pkg in allowlist")
            for (cert in certs) {
                assertTrue(json.contains(""""cert_fingerprint_sha256":"$cert""""), "missing cert for $pkg")
            }
        }
    }

    @Test
    fun `manifest queries lists every trusted browser`() {
        val manifest = listOf(
            File("src/main/AndroidManifest.xml"),
            File("app/src/main/AndroidManifest.xml"),
        ).first(File::exists)
        val doc = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(manifest)
        val packages = doc.getElementsByTagName("package")
        val queried = (0 until packages.length).map { idx ->
            packages.item(idx).attributes.getNamedItem("android:name").nodeValue
        }.toSet()
        val missing = TRUSTED_BROWSERS.keys - queried
        assertTrue(missing.isEmpty(), "Missing in <queries>: $missing")
    }
}
