package app.y3p.fill

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class LoginTest {
    private fun field(
        id: String,
        type: String,
        vararg hints: String,
        domain: String? = "a.example",
        isShown: Boolean = true,
    ) = Part(id, domain?.let { "https" }, domain, type = type, hints = hints.toList(), isShown = isShown)

    private fun form(vararg parts: Part<String>, scheme: String? = "https", domain: String? = "a.example") =
        Part(null, scheme, domain, isForm = true, parts = parts.toList())

    private fun page(vararg parts: Part<String>, scheme: String? = "https", domain: String? = "a.example") =
        listOf(Part(null, parts = listOf(form(*parts, scheme = scheme, domain = domain))))

    private fun found(account: String?, password: String?) = Login("https://a.example", account, password)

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
        for (hint in listOf("new-password", "section-a New-Password")) {
            assertNull(findLogin(page(field("name", "text"), field("password", "password", hint)), "password"))
        }
        val change = { hint: String -> page(field("old", "password", hint), field("new", "password"), field("again", "password")) }
        assertNull(findLogin(change(""), "old"))
        assertEquals(found(null, "old"), findLogin(change("current-password"), "old"))
        assertNull(findLogin(change("current-password"), "new"))
        assertNull(findLogin(page(field("name", "text"), field("code", "password", "one-time-code")), "code"))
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
    fun `ignores words that no browser knows`() {
        val page = page(
            field("company", "text", "organization"),
            field("name", "username", "nope"),
            field("password", "password", "false"),
        )
        assertEquals(found("name", "password"), findLogin(page, "name"))
    }

    @Test
    fun `fills in the account alone where a page asks for it first`() {
        val name = field("name", "email", "username")
        assertEquals(found("name", null), findLogin(page(name), "name"))
        // The password comes later, in the same form.
        assertEquals(found("name", null), findLogin(page(name, field("password", "password", isShown = false)), "name"))
        assertNull(findLogin(page(field("name", "email")), "name"))
        assertNull(findLogin(page(name, field("city", "text")), "name"))
        assertNull(findLogin(page(name, field("new", "password", "new-password")), "name"))
    }

    @Test
    fun `stays in the form that the user touched`() {
        val page = listOf(
            Part(
                null,
                "https",
                "a.example",
                parts = listOf(
                    form(field("search", "text")),
                    form(field("password", "password")),
                    form(field("mail", "email", "email"), field("new", "password", "new-password")),
                ),
            ),
        )
        assertEquals(found(null, "password"), findLogin(page, "password"))
        for (focused in listOf("search", "mail", "new")) assertNull(findLogin(page, focused))
    }

    @Test
    fun `fills only the website of the page`() {
        val login = arrayOf(field("name", "text"), field("password", "password"))
        assertNull(findLogin(page(*login, scheme = "http"), "password"))
        assertNull(findLogin(page(*login, scheme = "https", domain = null), "password"))
        assertNull(findLogin(page(*login, domain = "b.example"), "password"))

        // A frame of another website, also with the first one in it again.
        val inside = Part(null, "https", "a.example", parts = login.toList())
        val frame = Part(null, "https", "b.example", parts = listOf(inside) + field("mail", "text"))
        for (focused in listOf("password", "mail")) assertNull(findLogin(page(frame), focused))
    }

    @Test
    fun `fills no field that does not say its website`() {
        val upper = page(field("name", "text"), field("password", "password", domain = "A.example"))
        assertEquals(found("name", "password"), findLogin(upper, "name"))
        for (other in listOf("b.example", null)) {
            val alone = page(field("password", "password", domain = other))
            assertNull(findLogin(alone, "password"))
            val mixed = page(field("name", "text"), field("password", "password", domain = other))
            for (focused in listOf("name", "password")) assertNull(findLogin(mixed, focused))
        }
    }
}
