package app.y3p.fill

import android.app.PendingIntent
import android.content.Intent
import android.os.CancellationSignal
import android.service.autofill.AutofillService
import android.service.autofill.FillCallback
import android.service.autofill.FillRequest
import android.service.autofill.SaveCallback
import android.service.autofill.SaveRequest
import app.y3p.rust.SavePlan
import app.y3p.rust.prepareSaveLogin
import app.y3p.rust.start
import java.util.UUID
import java.util.concurrent.Executors

/** One after the other, so that many requests cannot hold up the phone. */
private val work = Executors.newSingleThreadExecutor()

/** Android asks it about each form. It answers without starting Flutter. */
class FillService : AutofillService() {
    override fun onFillRequest(request: FillRequest, cancelled: CancellationSignal, callback: FillCallback) {
        work.execute {
            if (cancelled.isCanceled) return@execute
            val answer = runCatching {
                val asked = request.fillContexts.last()
                val form = findForm(asked.structure, asked.focusedId, ::isBrowser)
                val save = findSaveForm(asked.structure, asked.focusedId, ::isBrowser)
                if (form != null || save != null) {
                    start(noBackupFilesDir.path)
                    answer(form, save)
                } else {
                    null
                }
            }.getOrNull()
            if (!cancelled.isCanceled) callback.onSuccess(answer)
        }
    }

    override fun onSaveRequest(request: SaveRequest, callback: SaveCallback) {
        work.execute {
            val intentSender = runCatching {
                val structure = request.fillContexts.last().structure
                val login = readSaveLogin(structure, ::isBrowser) ?: return@runCatching null
                start(noBackupFilesDir.path)
                when (val plan = prepareSaveLogin(login.origin, login.account, login.password)) {
                    SavePlan.AlreadySaved, SavePlan.Saved -> null
                    is SavePlan.Ask -> PendingIntent.getActivity(
                        this,
                        0,
                        Intent(this, SaveActivity::class.java)
                            .setIdentifier(UUID.randomUUID().toString())
                            .putExtra(SAVE_TOKEN, plan.token),
                        PendingIntent.FLAG_IMMUTABLE,
                    ).intentSender
                }
            }.getOrNull()
            if (intentSender != null) callback.onSuccess(intentSender) else callback.onSuccess()
        }
    }
}
