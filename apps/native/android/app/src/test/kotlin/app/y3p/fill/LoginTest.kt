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

    private fun saveField(
        id: String,
        type: String,
        text: String?,
        vararg hints: String,
        domain: String? = "a.example",
        isShown: Boolean = true,
    ) = Part(id, domain?.let { "https" }, domain, type = type, hints = hints.toList(), isShown = isShown, text = text)

    @Test
    fun `finds save forms for sign-in, sign-up and password change`() {
        val signUp = page(
            field("user", "email", "username"),
            field("pw1", "password", "new-password"),
            field("pw2", "password", "new-password"),
        )
        assertEquals(SaveForm("https://a.example", "user", listOf("pw1", "pw2")), findSaveForm(signUp, "pw1"))
        val withCode = page(field("code", "text", "one-time-code"), field("pw", "password"))
        assertNull(findSaveForm(withCode, "pw"))
        val four = page(field("a", "password"), field("b", "password"), field("c", "password"), field("d", "password"))
        assertNull(findSaveForm(four, "a"))
    }

    @Test
    fun `extracts submitted logins following extension rules`() {
        val signIn = page(
            saveField("user", "email", " alex@example.com "),
            saveField("pw", "password", "secret123"),
        )
        assertEquals(SavedLogin("https://a.example", "alex@example.com", "secret123", false), findSaveLogin(signIn))

        val signUp = page(
            saveField("user", "text", "alex", "username"),
            saveField("pw1", "password", "newpw", "new-password"),
            saveField("pw2", "password", "newpw", "new-password"),
        )
        assertEquals(SavedLogin("https://a.example", "alex", "newpw", true), findSaveLogin(signUp))

        val mismatch = page(
            saveField("pw1", "password", "one"),
            saveField("pw2", "password", "two"),
        )
        assertNull(findSaveLogin(mismatch))

        val change = page(
            saveField("user", "hidden", "alex", "username", isShown = false),
            saveField("old", "password", "oldpw", "current-password"),
            saveField("new", "password", "newpw", "new-password"),
        )
        assertEquals(SavedLogin("https://a.example", "alex", "newpw", true), findSaveLogin(change))

        val triple = page(
            saveField("old", "password", "oldpw"),
            saveField("new1", "password", "newpw"),
            saveField("new2", "password", "newpw"),
        )
        assertEquals(SavedLogin("https://a.example", null, "newpw", true), findSaveLogin(triple))

        val withOtp = page(
            saveField("user", "text", "alex"),
            saveField("otp", "text", "123456", "one-time-code"),
            saveField("pw", "password", "pw"),
        )
        assertNull(findSaveLogin(withOtp))

        val ambiguousAccount = page(
            saveField("first", "text", "Alex"),
            saveField("last", "text", "Smith"),
            saveField("pw", "password", "pw"),
        )
        assertEquals(SavedLogin("https://a.example", null, "pw", false), findSaveLogin(ambiguousAccount))

        val unmarkedWithNew = page(
            saveField("oldShown", "text", "oldpw"),
            saveField("pw", "password", "newpw", "new-password"),
        )
        assertEquals(SavedLogin("https://a.example", null, "newpw", true), findSaveLogin(unmarkedWithNew))

        val tooLong = page(saveField("pw", "password", "x".repeat(1001)))
        assertNull(findSaveLogin(tooLong))

        val crossOrigin = page(
            saveField("user", "text", "alex", domain = "a.example"),
            saveField("pw", "password", "pw", domain = "b.example"),
        )
        assertNull(findSaveLogin(crossOrigin))

        val afterPassword = page(
            field("submit", "submit"),
            saveField("pw", "password", "pw"),
            saveField("after", "email", "later@example.com"),
        )
        assertEquals(SavedLogin("https://a.example", null, "pw", false), findSaveLogin(afterPassword))
    }
}
