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

fun findForm(structure: AssistStructure, focused: AutofillId?, isBrowser: (String) -> Boolean): Form? {
    // Only a browser can say which website it shows: any other app could claim to be one.
    if (!isBrowser(structure.activityComponent.packageName)) return null
    val page = (0 until structure.windowNodeCount).map { structure.getWindowNodeAt(it).rootViewNode.part() }
    return findLogin(page, focused)?.let { Form(it.origin, it.account, it.password) }
}

private fun ViewNode.part(): Part<AutofillId> {
    val isInput = htmlInfo?.tag.equals("input", ignoreCase = true)
    val type = if (isInput) attribute("type").orEmpty() else null
    return Part(
        id = autofillId,
        scheme = webScheme,
        domain = webDomain,
        type = type,
        hints = autofillHints.orEmpty().toList(),
        isShown = visibility == View.VISIBLE && attribute("visibility") != "invisible" &&
            (type == null || (isEnabled && width >= 2 && height >= 2)),
        parts = (0 until childCount).map { getChildAt(it).part() },
    )
}

private fun ViewNode.attribute(name: String) =
    htmlInfo?.attributes?.firstOrNull { it.first.equals(name, ignoreCase = true) }?.second
