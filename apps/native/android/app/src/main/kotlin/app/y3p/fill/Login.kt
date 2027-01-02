package app.y3p.fill

/** What Android says about one part of a page, and what is in it. */
class Part<Id>(
    val id: Id?,
    val scheme: String? = null,
    val domain: String? = null,
    val isForm: Boolean = false,
    /** Of an `input` of HTML, otherwise `null`. */
    val type: String? = null,
    /** From `autocomplete`, as the website wrote it. */
    val hints: List<String> = emptyList(),
    val isShown: Boolean = true,
    val parts: List<Part<Id>> = emptyList(),
    /** Populated only when handling a save request, never during fill requests. */
    val text: String? = null,
)

/** At least one of the two. */
data class Login<Id>(val origin: String, val account: Id?, val password: Id?)

/** Form fields that should trigger a save request when submitted. */
data class SaveForm<Id>(val origin: String, val account: Id?, val passwords: List<Id>)

/** A login extracted from a submitted browser form. */
data class SavedLogin(val origin: String, val account: String?, val password: String, val isNew: Boolean)

/**
 * The login with the field that the user touched, by the rules of the extension (`fill/page.ts`).
 * `null` in doubt: then nothing is filled. Android does not say whether a field is transparent, cut off
 * or outside of the page, so such a field counts.
 */
fun <Id : Any> findLogin(page: List<Part<Id>>, focused: Id?): Login<Id>? {
    val all = page.flatMap { fields(it, null, null) }
    val touched = all.firstOrNull { focused != null && it.id == focused } ?: return null
    val origin = touched.origin ?: return null
    val fields = all.filter { it.origin == origin && it.form === touched.form }
    val passwords = fields.filter { it.type == "password" && !it.says("one-time-code") }
    val password = when (passwords.size) {
        0 -> null
        1 -> passwords.single().takeUnless { it.says("new-password") } ?: return null
        // To change it, or to make an account: only the website knows which one is the old one.
        else -> passwords.filter { it.says("current-password") }.singleOrNull() ?: return null
    }
    val texts = fields.filter { it.type in listOf("text", "email", "tel") }
    val marked = texts.filter { it.says("username") }.ifEmpty { texts.filter { it.says("email") } }
    val account = when {
        marked.isNotEmpty() -> marked.singleOrNull()
        password == null -> null
        else -> fields.takeWhile { it !== password }.lastOrNull { it.type in listOf("text", "email") && it.saysNothing }
    }
    // A page that asks for the account first. In a form with more to type, an email address is no login.
    if (password == null && fields.count { it.type in TYPED } != 1) return null
    if (focused != password?.id && focused != account?.id) return null
    return Login(origin, account?.id, password?.id)
}

/**
 * Finds a form with 1 to 3 visible password fields (including sign-up and change-password forms)
 * around [focused], requiring every field to name the same verified HTTPS origin.
 */
fun <Id : Any> findSaveForm(page: List<Part<Id>>, focused: Id?): SaveForm<Id>? {
    val all = page.flatMap { fields(it, null, null) }
    val touched = all.firstOrNull { focused != null && it.id == focused } ?: return null
    val origin = touched.origin ?: return null
    val fields = all.filter { it.origin == origin && it.form === touched.form }
    if (fields.any { it.isOther }) return null
    val passwords = fields.filter { it.isSavePassword }
    if (passwords.isEmpty() || passwords.size > 3) return null
    val account = fields.filter { it.type in listOf("text", "email", "tel") }.let { texts ->
        texts.filter { it.says("username") }
            .ifEmpty { texts.filter { it.says("email") } }
            .singleOrNull()
            ?: fields.takeWhile { it !== passwords.first() }
                .lastOrNull { it.type in listOf("text", "email") && it.saysNothing }
    }
    if (focused != account?.id && passwords.none { it.id == focused }) return null
    return SaveForm(origin, account?.id, passwords.map { it.id })
}

/**
 * Extracts a submitted login from a save structure, following `apps/extension/src/fill/login.ts`.
 * Returns `null` on ambiguity, missing origin, one-time-code/payment fields, or passwords over 1000 chars.
 */
fun <Id : Any> findSaveLogin(page: List<Part<Id>>): SavedLogin? {
    val all = page.flatMap { fields(it, null, null, includeHidden = true) }
    val passwords = all.filter { it.isShown && it.isSavePassword && !it.text.isNullOrEmpty() }
    val first = passwords.firstOrNull() ?: return null
    val origin = first.origin ?: return null
    if (passwords.any { it.origin != origin || it.form !== first.form }) return null
    val beside = all.filter { it.origin == origin && it.form === first.form }
    if (beside.any { it.isOther }) return null
    val (password, isNew) = when (passwords.size) {
        1 -> first.text!! to first.says("new-password")
        2 -> {
            val second = passwords[1]
            val isChange = first.says("current-password") && second.says("new-password")
            if (isChange || first.text == second.text) second.text!! to true else return null
        }
        3 -> {
            val second = passwords[1]
            val third = passwords[2]
            if (second.text == third.text && first.text != second.text) second.text!! to true else return null
        }
        else -> return null
    }
    if (password.length > 1000) return null
    val passwordValues = passwords.mapNotNull { it.text }.toSet()
    val named = beside.filter {
        it.type in listOf("text", "email", "tel", "hidden") &&
            !it.text.isNullOrBlank() &&
            it.text !in passwordValues
    }
    val marked = listOf("username", "email")
        .map { word -> named.filter { it.says(word) } }
        .firstOrNull { it.isNotEmpty() }
    val firstPasswordIndex = beside.indexOf(first)
    val others = named.filter { field ->
        field.isShown &&
            !field.isSavePassword &&
            (!isNew || field.type == "email") &&
            field.isUnmarkedForSave &&
            beside.indexOf(field) < firstPasswordIndex
    }
    val emails = others.filter { it.type == "email" }
    val candidates = marked ?: emails.ifEmpty { others }
    val account = if (candidates.size == 1) candidates.single().text!!.trim() else null
    return SavedLogin(origin, account, password, isNew)
}

private val TYPED = setOf("text", "email", "tel", "number", "url", "date")

/** The words of `autocomplete` that HTML knows for a field. A browser ignores others, such as `nope`. */
private val KNOWN = (
    "name honorific-prefix given-name additional-name family-name honorific-suffix nickname username " +
        "new-password current-password one-time-code organization-title organization street-address " +
        "address-line1 address-line2 address-line3 address-level4 address-level3 address-level2 address-level1 " +
        "country country-name postal-code cc-name cc-given-name cc-additional-name cc-family-name cc-number " +
        "cc-exp cc-exp-month cc-exp-year cc-csc cc-type transaction-currency transaction-amount language bday " +
        "bday-day bday-month bday-year sex url photo tel tel-country-code tel-national tel-area-code tel-local " +
        "tel-local-prefix tel-local-suffix tel-extension email impp"
).split(" ").toSet()

private class Field<Id>(
    val id: Id,
    val origin: String?,
    val form: Any?,
    val type: String,
    hints: List<String>,
    val isShown: Boolean = true,
    val text: String? = null,
) {
    private val words = hints.flatMap { it.lowercase().split(Regex("\\s+")) }.filter { it.isNotEmpty() }
    val saysNothing = words.none { it in KNOWN }
    val isUnmarkedForSave = words.all { it == "on" || it == "off" }
    val isOther = words.any { it == "one-time-code" || it.startsWith("cc-") }
    val isSavePassword = (type == "password" && !isOther) ||
        (type == "text" && (says("current-password") || says("new-password")))

    fun says(word: String) = word in words
}

/** Nobody may fill in what is in here. */
private const val NOWHERE = ""

/** HTML takes a type that it does not know for text. */
private fun typeOf(type: String) = type.lowercase().let { if (it in TYPED || it in OTHER_TYPES) it else "text" }

private val OTHER_TYPES = setOf(
    "password", "hidden", "search", "month", "week", "time", "datetime-local", "range", "color", "checkbox",
    "radio", "file", "submit", "image", "reset", "button",
)

/**
 * The visible ones, in the order of the page. [around] is the website that they are in, or `null` if
 * no part has said one yet. A part of another website, and all that is in it, is [NOWHERE].
 */
private fun <Id : Any> fields(
    part: Part<Id>,
    around: String?,
    form: Any?,
    includeHidden: Boolean = false,
): List<Field<Id>> {
    if (!part.isShown && !includeHidden) return emptyList()
    val own = when {
        part.domain == null && part.scheme == null -> around
        part.domain.isNullOrEmpty() || !part.scheme.equals("https", ignoreCase = true) -> NOWHERE
        else -> "https://${part.domain.lowercase()}"
    }
    val origin = if (around == null || around == own) own else NOWHERE
    val inside = if (part.isForm) part else form
    val field = if (part.id != null && part.type != null) {
        // A field has to name its website itself. Otherwise it can be in a frame of another one: Chrome puts
        // the fields of all frames into one form, and before version 145 it does not say where they are.
        val named = origin?.takeIf { it != NOWHERE && part.domain != null }
        listOf(Field(part.id, named, inside, typeOf(part.type), part.hints, part.isShown, part.text))
    } else {
        emptyList()
    }
    return field + part.parts.flatMap { fields(it, origin, inside, includeHidden) }
}
