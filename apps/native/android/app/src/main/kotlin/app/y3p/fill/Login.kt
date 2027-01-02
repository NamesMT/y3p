package app.y3p.fill

/** What Android says about one part of a page, and what is in it. */
class Part<Id>(
    val id: Id?,
    val scheme: String? = null,
    val domain: String? = null,
    /** Of an `input` of HTML, otherwise `null`. */
    val type: String? = null,
    /** From `autocomplete`. */
    val hints: List<String> = emptyList(),
    val isShown: Boolean = true,
    val parts: List<Part<Id>> = emptyList(),
)

data class Login<Id>(val origin: String, val account: Id?, val password: Id)

/**
 * The login with the field that the user touched, by the rules of the extension (`fill/page.ts`).
 * `null` in doubt: then nothing is filled.
 */
fun <Id : Any> findLogin(page: List<Part<Id>>, focused: Id?): Login<Id>? {
    val all = page.flatMap { fields(it, null) }
    val origin = all.firstOrNull { focused != null && it.id == focused }?.origin ?: return null
    val fields = all.filter { it.origin == origin }
    val passwords = fields.filter { it.type == "password" && !it.says("one-time-code") }
    val password = when (passwords.size) {
        1 -> passwords.single().takeUnless { it.says("new-password", "newpassword") }
        // To change it, or to make an account: only the website knows which one is the old one.
        else -> passwords.filter { it.says("current-password") }.singleOrNull()
    } ?: return null
    val texts = fields.filter { it.type in listOf("text", "email", "tel") }
    val marked = texts.filter { it.says("username") }.ifEmpty { texts.filter { it.says("email") } }
    val account = if (marked.isEmpty()) {
        fields.takeWhile { it !== password }.lastOrNull { it.type in listOf("text", "email") && it.saysNothing }
    } else {
        marked.singleOrNull()
    }
    if (focused != password.id && focused != account?.id) return null
    return Login(origin, account?.id, password.id)
}

private class Field<Id>(val id: Id, val origin: String?, val type: String, hints: List<String>) {
    private val words = hints.flatMap { it.lowercase().split(Regex("\\s+")) }.filter { it.isNotEmpty() }
    val saysNothing = words.all { it == "on" || it == "off" }

    fun says(vararg any: String) = any.any(words::contains)
}

/** Nobody may fill in what is in here. */
private const val NOWHERE = ""

/**
 * The visible ones, in the order of the page. [around] is the website that they are in, or `null` if
 * no part has said one yet. A part of another website, and all that is in it, is [NOWHERE].
 */
private fun <Id : Any> fields(part: Part<Id>, around: String?): List<Field<Id>> {
    if (!part.isShown) return emptyList()
    val own = when {
        part.domain == null && part.scheme == null -> around
        part.domain.isNullOrEmpty() || !part.scheme.equals("https", ignoreCase = true) -> NOWHERE
        else -> "https://${part.domain.lowercase()}"
    }
    val origin = if (around == null || around == own) own else NOWHERE
    val field = if (part.id != null && part.type != null) {
        listOf(Field(part.id, origin?.takeIf { it != NOWHERE }, part.type.lowercase().ifEmpty { "text" }, part.hints))
    } else {
        emptyList()
    }
    // Chrome names the website of every field or of none. Android leaves out one without an address,
    // such as that of a frame with `sandbox`.
    val isNamed = part.parts.any { it.domain != null }
    return field + part.parts.flatMap {
        fields(it, if (isNamed && it.domain == null) NOWHERE else origin)
    }
}
