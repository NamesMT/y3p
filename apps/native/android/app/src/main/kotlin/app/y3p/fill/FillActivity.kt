package app.y3p.fill

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.Parcelable
import android.service.autofill.Dataset
import android.view.View
import android.view.WindowManager
import android.view.autofill.AutofillManager
import android.view.inputmethod.EditorInfo
import android.widget.AdapterView
import android.widget.Button
import android.widget.EditText
import android.widget.TextView
import android.widget.ArrayAdapter
import android.widget.Spinner
import app.y3p.Finger
import app.y3p.hasFinger
import app.y3p.rust.LockedVault
import app.y3p.R
import app.y3p.inChosenLanguage
import app.y3p.rust.Problem
import app.y3p.rust.fingerprint
import app.y3p.rust.isOpen
import app.y3p.rust.lockedVaults
import app.y3p.rust.logins
import app.y3p.rust.start
import app.y3p.rust.unlock
import app.y3p.rust.vaults
import app.y3p.unlockWithFinger
import kotlin.concurrent.thread

/** Opens the vault if it is locked, and hands over what the user chose. */
class FillActivity : Activity() {
    private lateinit var form: Form

    override fun attachBaseContext(context: Context) = super.attachBaseContext(context.inChosenLanguage())

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        @Suppress("DEPRECATION")
        form = intent.getParcelableExtra(FORM) ?: return finish()
        later({
            start(noBackupFilesDir.path)
            val isOpen = isOpen()
            val requestedVault = intent.getStringExtra(VAULT)
            if (!isOpen) {
                Pair(false, null as Parcelable?)
            } else if (requestedVault == null && logins(form.origin).isEmpty() && lockedVaults().isNotEmpty()) {
                Pair(false, null as Parcelable?)
            } else {
                try {
                    Pair(true, answer())
                } catch (_: Problem.NotOpen) {
                    Pair(false, null as Parcelable?)
                }
            }
        }) { done ->
            val (ready, answer) = done.getOrElse { return@later say(R.string.native_failed) }
            if (ready) finish(answer) else ask()
        }
    }

    /** `work` away from the screen, and `then` back on it, unless the user has left. */
    private fun <T> later(work: () -> T, then: (Result<T>) -> Unit) {
        thread {
            val done = runCatching(work)
            runOnUiThread { if (!isDestroyed && !isFinishing) then(done) }
        }
    }

    private fun ask() {
        val requested = intent.getStringExtra(VAULT)
        later({ lockedVaults().filter { requested == null || it.id == requested } }) { found ->
            val choices = found.getOrNull()
            if (choices.isNullOrEmpty()) say(R.string.native_failed) else ask(choices)
        }
    }

    private fun ask(choices: List<LockedVault>) {
        setContentView(R.layout.unlock)
        val picker = findViewById<Spinner>(R.id.vault)
        val labels = choices.map { it.name ?: getString(R.string.vault_unnamed, it.number.toString().padStart(2, '0')) }
        picker.adapter = ArrayAdapter(this, android.R.layout.simple_spinner_dropdown_item, labels)
        val typed = findViewById<EditText>(R.id.password)
        val button = findViewById<Button>(R.id.unlock)
        val finger = findViewById<Button>(R.id.finger)
        val problem = findViewById<TextView>(R.id.problem)
        var chosenId = choices[0].id
        fun refreshFinger(id: String) {
            chosenId = id
            finger.visibility = View.GONE
            later({ hasFinger() && fingerprint(id) != null }) { ready ->
                if (chosenId == id && ready.getOrNull() == true) {
                    finger.visibility = View.VISIBLE
                }
            }
        }
        picker.onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
            override fun onItemSelected(parent: AdapterView<*>?, view: View?, position: Int, id: Long) {
                refreshFinger(choices[position].id)
            }
            override fun onNothingSelected(parent: AdapterView<*>?) {}
        }
        refreshFinger(choices[0].id)
        finger.setOnClickListener {
            if (!button.isEnabled) return@setOnClickListener
            val id = choices[picker.selectedItemPosition].id
            problem.text = ""
            button.isEnabled = false
            picker.isEnabled = false
            finger.isEnabled = false
            unlockWithFinger(id, getString(R.string.native_unlock)) { result ->
                if (isDestroyed || isFinishing) return@unlockWithFinger
                when (result) {
                    Finger.DONE -> later({ answer() }) { done ->
                        button.isEnabled = true
                        picker.isEnabled = true
                        finger.isEnabled = true
                        done.fold(onSuccess = { finish(it) }, onFailure = { problem.setText(R.string.native_failed) })
                    }
                    Finger.OVER -> {
                        button.isEnabled = true
                        picker.isEnabled = true
                        finger.isEnabled = true
                        finger.visibility = View.GONE
                        problem.setText(R.string.native_fingerOver)
                    }
                    Finger.NO -> {
                        button.isEnabled = true
                        picker.isEnabled = true
                        finger.isEnabled = true
                    }
                    Finger.FAILED -> {
                        button.isEnabled = true
                        picker.isEnabled = true
                        finger.isEnabled = true
                        problem.setText(R.string.native_failed)
                    }
                }
            }
        }
        fun open() {
            if (!button.isEnabled) return
            button.isEnabled = false
            finger.isEnabled = false
            problem.text = ""
            val id = choices[picker.selectedItemPosition].id
            picker.isEnabled = false
            val text = typed.text.toString()
            typed.text.clear()
            later({
                unlock(id, text)
                answer()
            }) { done ->
                picker.isEnabled = true
                button.isEnabled = true
                finger.isEnabled = true
                when (done.exceptionOrNull()) {
                    null -> finish(done.getOrNull())
                    is Problem.TooSoon -> problem.setText(R.string.native_busy)
                    is Problem.WrongCredential -> problem.setText(R.string.lock_wrong)
                    else -> problem.setText(R.string.native_failed)
                }
            }
        }
        button.setOnClickListener { open() }
        typed.setOnEditorActionListener { _, action, _ -> (action == EditorInfo.IME_ACTION_DONE).also { if (it) open() } }
        typed.requestFocus()
    }

    /** `null` if there is nothing to fill in. */
    private fun answer(): Parcelable? {
        val vault = intent.getStringExtra(VAULT)
        val entry = intent.getStringExtra(ENTRY)
        return if (vault != null && entry != null) filled(form, vault, entry) else answer(form)
    }

    private fun finish(answer: Parcelable?) {
        if (answer == null) return say(R.string.native_noLogin)
        val result = Intent().putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT, answer)
        // Otherwise Android keeps the password in the row, and fills it in again after y3p was locked.
        // Android 10 and 11 do not know this, and keep it until the page is left.
        if (answer is Dataset) result.putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT_EPHEMERAL_DATASET, true)
        setResult(RESULT_OK, result)
        finish()
    }

    /** Nothing is filled in. An answer without anything in it makes Android take the row away. */
    private fun say(text: Int) {
        setResult(RESULT_OK, Intent())
        setContentView(R.layout.say)
        findViewById<TextView>(R.id.text).setText(text)
        findViewById<Button>(R.id.close).setOnClickListener { finish() }
    }
}
