package app.y3p.fill

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.IntentSender
import android.service.autofill.Dataset
import android.service.autofill.FillResponse
import android.service.autofill.SaveInfo
import android.view.View
import android.view.autofill.AutofillValue
import android.widget.RemoteViews
import app.y3p.R
import app.y3p.inChosenLanguage
import app.y3p.rust.isOpen
import app.y3p.rust.lockedVaults
import app.y3p.rust.login
import app.y3p.rust.logins
import app.y3p.rust.vaults
import java.util.UUID

const val FORM = "form"
const val VAULT = "vault"
const val ENTRY = "entry"

/**
 * The rows below a form, or `null` if there is nothing to offer or save. They have no password: only the one that
 * the user touches is read, by [FillActivity].
 */
fun Context.answer(form: Form?, save: SaveForm<android.view.autofill.AutofillId>? = null): FillResponse? {
    val hasVaults = vaults().isNotEmpty()
    val saveInfo = if (save != null && hasVaults) {
        val kind = if (save.account != null) SaveInfo.SAVE_DATA_TYPE_USERNAME or SaveInfo.SAVE_DATA_TYPE_PASSWORD
        else SaveInfo.SAVE_DATA_TYPE_PASSWORD
        SaveInfo.Builder(kind, save.passwords.toTypedArray()).apply {
            save.account?.let { setOptionalIds(arrayOf(it)) }
            setFlags(SaveInfo.FLAG_SAVE_ON_ALL_VIEWS_INVISIBLE)
        }.build()
    } else {
        null
    }
    if (form == null) {
        return saveInfo?.let { FillResponse.Builder().setSaveInfo(it).build() }
    }
    val fields = listOfNotNull(form.account, form.password).toTypedArray()
    if (!isOpen()) {
        if (!hasVaults) return null
        val answer = FillResponse.Builder()
            .setAuthentication(fields, ask { putExtra(FORM, form) }, row(inChosenLanguage().getString(R.string.native_unlock), null))
        saveInfo?.let(answer::setSaveInfo)
        return answer.build()
    }
    val fitting = logins(form.origin).filter { form.password != null || !it.account.isNullOrEmpty() }
    if (fitting.isEmpty()) {
        if (lockedVaults().isNotEmpty()) {
            val answer = FillResponse.Builder()
                .setAuthentication(
                    fields,
                    ask { putExtra(FORM, form) },
                    row(inChosenLanguage().getString(R.string.native_unlock), null),
                )
            saveInfo?.let(answer::setSaveInfo)
            return answer.build()
        }
        return saveInfo?.let { FillResponse.Builder().setSaveInfo(it).build() }
    }
    val answer = FillResponse.Builder()
    for (login in fitting) {
        val row = Dataset.Builder(row(login.name, login.account))
        fields.forEach { row.setValue(it, null) }
        row.setAuthentication(
            ask {
                putExtra(FORM, form)
                putExtra(VAULT, login.vault)
                putExtra(ENTRY, login.entry)
            },
        )
        answer.addDataset(row.build())
    }
    saveInfo?.let(answer::setSaveInfo)
    return answer.build()
}

/**
 * What goes into the form, or `null` if that is nothing. What the user typed as the account stays if the
 * entry has none.
 */
fun Context.filled(form: Form, vault: String, entry: String): Dataset? {
    val login = login(vault, entry, form.origin, form.password != null)
    val filled = Dataset.Builder(row(login.name, login.account))
    val account = login.account
    if (form.account != null && !account.isNullOrEmpty()) {
        filled.setValue(form.account, AutofillValue.forText(account))
    } else if (form.password == null) {
        return null
    }
    form.password?.let { filled.setValue(it, AutofillValue.forText(login.password)) }
    return filled.build()
}

private fun Context.row(name: String, account: String?) = RemoteViews(packageName, R.layout.fill_row).apply {
    setTextViewText(R.id.name, name)
    setTextViewText(R.id.account, account)
    setViewVisibility(R.id.account, if (account.isNullOrEmpty()) View.GONE else View.VISIBLE)
}

/**
 * Android adds its own values to it, so it has to be mutable. It can only start our own activity. Without
 * an identifier, two of them would count as the same one, and the later would change the earlier.
 */
private fun Context.ask(extras: Intent.() -> Unit): IntentSender = PendingIntent.getActivity(
    this,
    0,
    Intent(this, FillActivity::class.java).setIdentifier(UUID.randomUUID().toString()).apply(extras),
    PendingIntent.FLAG_MUTABLE,
).intentSender
