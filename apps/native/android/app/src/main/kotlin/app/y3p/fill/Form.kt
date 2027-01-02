package app.y3p.fill

import android.app.assist.AssistStructure
import android.app.assist.AssistStructure.ViewNode
import android.os.Parcelable
import android.view.View
import android.view.autofill.AutofillId
import kotlinx.parcelize.Parcelize

/** The fields to fill in, and the website that they belong to. */
@Parcelize
class Form(val origin: String, val account: AutofillId?, val password: AutofillId?) : Parcelable

fun findForm(structure: AssistStructure, focused: AutofillId?, isBrowser: (String) -> Boolean): Form? {
    // Only a browser can say which website it shows: any other app could claim to be one.
    if (!isBrowser(structure.activityComponent.packageName)) return null
    val page = (0 until structure.windowNodeCount).map { structure.getWindowNodeAt(it).rootViewNode.part(focused, false) }
    return findLogin(page, focused)?.let { Form(it.origin, it.account, it.password) }
}

fun findSaveForm(
    structure: AssistStructure,
    focused: AutofillId?,
    isBrowser: (String) -> Boolean,
): SaveForm<AutofillId>? {
    if (!isBrowser(structure.activityComponent.packageName)) return null
    val page = (0 until structure.windowNodeCount).map { structure.getWindowNodeAt(it).rootViewNode.part(focused, false) }
    return findSaveForm(page, focused)
}

fun readSaveLogin(structure: AssistStructure, isBrowser: (String) -> Boolean): SavedLogin? {
    if (!isBrowser(structure.activityComponent.packageName)) return null
    val page = (0 until structure.windowNodeCount).map { structure.getWindowNodeAt(it).rootViewNode.part(null, true) }
    return findSaveLogin(page)
}

private fun ViewNode.part(focused: AutofillId?, withText: Boolean): Part<AutofillId> {
    val isInput = htmlInfo?.tag.equals("input", ignoreCase = true)
    val type = if (isInput) attribute("type").orEmpty() else null
    val value = if (withText) autofillValue?.takeIf { it.isText }?.textValue?.toString() else null
    return Part(
        id = autofillId,
        scheme = webScheme,
        domain = webDomain,
        isForm = htmlInfo?.tag.equals("form", ignoreCase = true),
        type = type,
        hints = autofillHints.orEmpty().toList(),
        // Chrome keeps the size that a field had first, also if the page has shown it since. What the
        // user touches is there.
        isShown = visibility == View.VISIBLE && (type == null || (autofillId != null && autofillId == focused) ||
            (attribute("visibility") != "invisible" && width >= 2 && height >= 2)),
        parts = (0 until childCount).map { getChildAt(it).part(focused, withText) },
        text = value,
    )
}

private fun ViewNode.attribute(name: String) =
    htmlInfo?.attributes?.firstOrNull { it.first.equals(name, ignoreCase = true) }?.second
