package app.y3p.fill

import android.os.CancellationSignal
import android.service.autofill.AutofillService
import android.service.autofill.FillCallback
import android.service.autofill.FillRequest
import android.service.autofill.SaveCallback
import android.service.autofill.SaveRequest
import app.y3p.rust.start

/** Android asks it about each form. It answers without starting Flutter. */
class FillService : AutofillService() {
    override fun onFillRequest(request: FillRequest, cancelled: CancellationSignal, callback: FillCallback) {
        val asked = request.fillContexts.last()
        val form = findForm(asked.structure, asked.focusedId, ::isBrowser)
        val answer = form?.let {
            runCatching {
                start(noBackupFilesDir.path)
                answer(it)
            }.getOrNull()
        }
        callback.onSuccess(answer)
    }

    override fun onSaveRequest(request: SaveRequest, callback: SaveCallback) = callback.onSuccess()
}
