package app.y3p.fill

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class LoginTest {
    private fun field(id: String, type: String, vararg hints: String, domain: String? = null, isShown: Boolean = true) =
        Part(id, domain?.let { "https" }, domain, type, hints.toList(), isShown)

    private fun page(vararg parts: Part<String>, scheme: String? = "https", domain: String? = "a.example") =
        listOf(Part(null, parts = listOf(Part(null, scheme, domain, parts = parts.toList()))))

    private fun found(account: String?, password: String) = Login("https://a.example", account, password)

    @Test
    fun `takes the account before the password`() {
        val page = page(field("search", "text"), field("name", "email"), field("password", "password"), field("more", "text"))
        for (focused in listOf("name", "password")) {
            assertEquals(found("name", "password"), findLogin(page, focused))
        }
        for (focused in listOf("search", "more", "other", null)) assertNull(findLogin(page, focused))
        assertEquals(found(null, "password"), findLogin(page(field("password", "password")), "password"))
    }

    @Test
    fun `believes what the website says about a field`() {
        val marked = page(
            field("name", "text", "section-a username"),
            field("mail", "email", "email"),
            field("password", "password", "CURRENT-PASSWORD"),
        )
        assertEquals(found("name", "password"), findLogin(marked, "password"))
        val two = page(field("a", "text", "username"), field("b", "text", "username"), field("password", "password"))
        assertEquals(found(null, "password"), findLogin(two, "password"))
        val other = page(field("name", "text", "off"), field("code", "text", "one-time-code"), field("password", "password"))
        assertEquals(found("name", "password"), findLogin(other, "password"))
    }

    @Test
    fun `never takes a new password or a code`() {
        for (hint in listOf("new-password", "newPassword", "one-time-code")) {
            assertNull(findLogin(page(field("name", "text"), field("password", "password", hint)), "password"))
        }
        val change = { hint: String -> page(field("old", "password", hint), field("new", "password"), field("again", "password")) }
        assertNull(findLogin(change(""), "old"))
        assertEquals(found(null, "old"), findLogin(change("current-password"), "old"))
        assertNull(findLogin(change("current-password"), "new"))
        // The website did not mark the field that is left.
        assertNull(findLogin(page(field("old", "password"), field("new", "password", "new-password")), "old"))
    }

    @Test
    fun `leaves out what nobody sees`() {
        val hidden = page(field("trap", "password", isShown = false), field("password", "password"))
        assertEquals(found(null, "password"), findLogin(hidden, "password"))
        val around = Part(null, isShown = false, parts = listOf(field("password", "password")))
        assertNull(findLogin(page(around), "password"))
    }

    @Test
    fun `fills only the website of the page`() {
        val login = arrayOf(field("name", "text"), field("password", "password"))
        assertNull(findLogin(page(*login, scheme = "http"), "password"))
        assertNull(findLogin(page(*login, scheme = "https", domain = null), "password"))
        assertNull(findLogin(page(*login, scheme = null), "password"))
        assertNull(findLogin(page(*login, scheme = null, domain = null), "password"))

        // A frame of another website, also with the first one in it again.
        val inside = Part(null, "https", "a.example", parts = login.toList())
        val frame = Part(null, "https", "b.example", parts = listOf(inside) + field("mail", "text"))
        for (focused in listOf("password", "mail")) assertNull(findLogin(page(frame), focused))
        val http = Part(null, "http", "a.example", parts = login.toList())
        assertNull(findLogin(page(http), "password"))
    }

    @Test
    fun `reads the website of each field`() {
        val own = { id: String, type: String, domain: String? -> field(id, type, domain = domain) }
        val same = page(own("name", "text", "a.example"), own("password", "password", "A.example"))
        assertEquals(found("name", "password"), findLogin(same, "name"))
        for (other in listOf("b.example", null)) {
            val mixed = page(own("name", "text", "a.example"), own("password", "password", other))
            for (focused in listOf("name", "password")) assertNull(findLogin(mixed, focused))
        }
    }
}
