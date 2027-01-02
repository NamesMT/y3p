package app.y3p.fill

import android.os.CancellationSignal
import android.service.autofill.AutofillService
import android.service.autofill.FillCallback
import android.service.autofill.FillRequest
import android.service.autofill.SaveCallback
import android.service.autofill.SaveRequest
import app.y3p.rust.start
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
                findForm(asked.structure, asked.focusedId, ::isBrowser)?.let {
                    start(noBackupFilesDir.path)
                    answer(it)
                }
            }.getOrNull()
            if (!cancelled.isCanceled) callback.onSuccess(answer)
        }
    }

    override fun onSaveRequest(request: SaveRequest, callback: SaveCallback) = callback.onSuccess()
}
