package app.y3p.fill

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.os.Parcelable
import android.view.WindowManager
import android.view.autofill.AutofillManager
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.EditText
import android.widget.TextView
import app.y3p.R
import app.y3p.rust.Problem
import app.y3p.rust.isOpen
import app.y3p.rust.start
import app.y3p.rust.unlock
import app.y3p.rust.vaults
import kotlin.concurrent.thread

/** Opens the vault if it is locked, and hands over what the user chose. */
class FillActivity : Activity() {
    private lateinit var form: Form

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        @Suppress("DEPRECATION")
        form = intent.getParcelableExtra(FORM) ?: return finish()
        later({
            start(noBackupFilesDir.path)
            val isOpen = isOpen()
            isOpen to if (isOpen) answer() else null
        }) { done ->
            val (isOpen, answer) = done.getOrElse { return@later finish() }
            if (isOpen) finish(answer) else ask()
        }
    }

    /** `work` away from the screen, and `then` back on it, unless the user has left. */
    private fun <T> later(work: () -> T, then: (Result<T>) -> Unit) {
        thread {
            val done = runCatching(work)
            runOnUiThread { if (!isDestroyed) then(done) }
        }
    }

    private fun ask() {
        setContentView(R.layout.unlock)
        val typed = findViewById<EditText>(R.id.password)
        val button = findViewById<Button>(R.id.unlock)
        val problem = findViewById<TextView>(R.id.problem)
        fun open() {
            if (!button.isEnabled) return
            button.isEnabled = false
            problem.text = ""
            val text = typed.text.toString()
            later({
                open(text)
                answer()
            }) { done ->
                button.isEnabled = true
                when (done.exceptionOrNull()) {
                    null -> finish(done.getOrNull())
                    is Problem.WrongCredential -> problem.setText(R.string.wrong_password)
                    else -> problem.setText(R.string.failed)
                }
            }
        }
        button.setOnClickListener { open() }
        typed.setOnEditorActionListener { _, action, _ -> (action == EditorInfo.IME_ACTION_DONE).also { if (it) open() } }
        typed.requestFocus()
    }

    /** The vault of the entry that the user chose, or the first one with this password. */
    private fun open(password: String) {
        val vaults = intent.getStringExtra(VAULT)?.let(::listOf) ?: vaults()
        for (vault in vaults) {
            try {
                return unlock(vault, password)
            } catch (wrong: Problem.WrongCredential) {
                if (vault == vaults.last()) throw wrong
            }
        }
    }

    /** `null` if there is nothing to fill in. */
    private fun answer(): Parcelable? {
        val vault = intent.getStringExtra(VAULT)
        val entry = intent.getStringExtra(ENTRY)
        return if (vault != null && entry != null) filled(form, vault, entry) else answer(form)
    }

    private fun finish(answer: Parcelable?) {
        if (answer != null) {
            setResult(RESULT_OK, Intent().putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT, answer))
        }
        finish()
    }
}
