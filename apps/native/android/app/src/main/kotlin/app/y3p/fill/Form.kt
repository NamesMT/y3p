package app.y3p.fill

import android.app.assist.AssistStructure
import android.app.assist.AssistStructure.ViewNode
import android.os.Parcelable
import android.view.View
import android.view.autofill.AutofillId
import kotlinx.parcelize.Parcelize

/** The fields to fill in, and the website that they belong to. */
@Parcelize
class Form(val origin: String, val account: AutofillId?, val password: AutofillId) : Parcelable

/** `null` in doubt: then nothing is filled. */
fun findForm(structure: AssistStructure, focused: AutofillId?, isBrowser: (String) -> Boolean): Form? {
    // Only a browser can say which website it shows: any other app could claim to be one.
    if (!isBrowser(structure.activityComponent.packageName)) return null
    val nodes = (0 until structure.windowNodeCount).flatMap { all(structure.getWindowNodeAt(it).rootViewNode, null) }
    val at = nodes.indexOfFirst { it.node.autofillId == focused }.takeIf { it >= 0 } ?: return null
    val origin = nodes[at].origin ?: return null
    // A page can have parts of other websites: only those of the one with the focus.
    val fields = nodes.filter { it.origin == origin && it.node.autofillId != null && it.node.visibility == View.VISIBLE }
    val password = fields.firstOrNull { it.node.isPassword } ?: return null
    val account = fields.firstOrNull { it.node.isAccount }
        ?: fields.takeWhile { it !== password }.lastOrNull { it.node.isText }
    return Form(origin, account?.node?.autofillId, password.node.autofillId!!)
}

private data class Found(val node: ViewNode, val origin: String?)

/** In the order of the page. A node without a domain is in the document of the one around it. */
private fun all(node: ViewNode, around: String?): List<Found> {
    val origin = when {
        node.webDomain == null -> around
        node.webScheme == "https" -> "https://${node.webDomain}"
        else -> null
    }
    return listOf(Found(node, origin)) + (0 until node.childCount).flatMap { all(node.getChildAt(it), origin) }
}

private val ViewNode.isInput get() = htmlInfo?.tag.equals("input", ignoreCase = true)

private val ViewNode.type
    get() = htmlInfo?.attributes?.firstOrNull { it.first.equals("type", ignoreCase = true) }?.second?.lowercase()

/** Whether the website says so with `autocomplete`. */
private fun ViewNode.isMarked(hint: String) = autofillHints.orEmpty().any { it.equals(hint, ignoreCase = true) }

private val ViewNode.isPassword get() = isInput && type == "password" && !isMarked("new-password")

private val ViewNode.isText get() = isInput && type in listOf(null, "", "text", "email", "tel") && !isMarked("one-time-code")

private val ViewNode.isAccount get() = isText && isMarked("username")
