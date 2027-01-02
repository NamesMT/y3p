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
        start(noBackupFilesDir.path)
        if (isOpen()) answerAndFinish() else ask()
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
            thread {
                val error = runCatching { unlock(vaults().first(), text) }.exceptionOrNull()
                runOnUiThread {
                    button.isEnabled = true
                    when (error) {
                        null -> answerAndFinish()
                        is Problem.WrongCredential -> problem.setText(R.string.wrong_password)
                        else -> problem.setText(R.string.failed)
                    }
                }
            }
        }
        button.setOnClickListener { open() }
        typed.setOnEditorActionListener { _, action, _ -> (action == EditorInfo.IME_ACTION_DONE).also { if (it) open() } }
        typed.requestFocus()
    }

    private fun answerAndFinish() {
        val vault = intent.getStringExtra(VAULT)
        val entry = intent.getStringExtra(ENTRY)
        val answer: Parcelable? = runCatching {
            if (vault != null && entry != null) filled(form, vault, entry) else answer(form)
        }.getOrNull()
        if (answer != null) {
            setResult(RESULT_OK, Intent().putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT, answer))
        }
        finish()
    }
}
