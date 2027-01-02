package app.y3p.fill

import android.app.Activity
import android.content.Context
import android.os.Bundle
import android.view.View
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.widget.AdapterView
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.Spinner
import android.widget.TextView
import app.y3p.Finger
import app.y3p.R
import app.y3p.hasFinger
import app.y3p.inChosenLanguage
import app.y3p.rust.LockedVault
import app.y3p.rust.Problem
import app.y3p.rust.cancelSaveLogin
import app.y3p.rust.commitSaveLogin
import app.y3p.rust.fingerprint
import app.y3p.rust.previewSaveLogin
import app.y3p.rust.start
import app.y3p.rust.unlock
import app.y3p.rust.vaults
import app.y3p.rust.writableOpenVaults
import app.y3p.unlockWithFinger
import kotlin.concurrent.thread

internal const val SAVE_TOKEN = "save_token"

/**
 * Unlocks or chooses a vault for a login captured by `FillService.onSaveRequest`.
 * Only an opaque token travels through the Intent; the password stays in Rust memory.
 */
class SaveActivity : Activity() {
    private var token: Long = -1L
    private var committed = false

    override fun attachBaseContext(context: Context) = super.attachBaseContext(context.inChosenLanguage())

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        token = intent.getLongExtra(SAVE_TOKEN, -1L)
        if (token < 0L) return finish()
        later({
            start(noBackupFilesDir.path)
            val open = writableOpenVaults()
            val all = if (open.isEmpty()) vaults() else emptyList()
            open to all
        }) { done ->
            val (open, all) = done.getOrElse { return@later say(R.string.native_failed) }
            when {
                open.isNotEmpty() -> chooseVault(open.map { LockedVault(it.id, it.number, it.name) })
                all.isNotEmpty() -> askUnlock(all)
                else -> say(R.string.native_failed)
            }
        }
    }

    override fun onDestroy() {
        if (!committed && !isChangingConfigurations && token >= 0L) runCatching { cancelSaveLogin(token) }
        super.onDestroy()
    }

    private fun <T> later(work: () -> T, then: (Result<T>) -> Unit) {
        thread {
            val done = runCatching(work)
            runOnUiThread { if (!isDestroyed && !isFinishing) then(done) }
        }
    }

    private fun chooseVault(choices: List<LockedVault>) {
        setContentView(R.layout.save_login)
        val originView = findViewById<TextView>(R.id.origin)
        val accountView = findViewById<TextView>(R.id.account)
        val picker = findViewById<Spinner>(R.id.vault)
        val problem = findViewById<TextView>(R.id.problem)
        val cancel = findViewById<Button>(R.id.cancel)
        val save = findViewById<Button>(R.id.save)
        val labels = choices.map { it.name ?: getString(R.string.vault_unnamed, it.number.toString().padStart(2, '0')) }
        picker.adapter = ArrayAdapter(this, android.R.layout.simple_spinner_dropdown_item, labels)
        fun updatePreview(id: String) {
            later({ previewSaveLogin(token, id) }) { done ->
                val preview = done.getOrElse { return@later say(R.string.native_failed) }
                originView.text = preview.origin
                accountView.text = preview.account
                accountView.visibility = if (preview.account.isNullOrEmpty()) View.GONE else View.VISIBLE
                if (preview.isUpdate) {
                    save.text = getString(R.string.popup_loginUpdate, preview.entryName ?: preview.origin)
                } else {
                    save.setText(R.string.popup_loginNew)
                }
            }
        }
        picker.onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
            override fun onItemSelected(parent: AdapterView<*>?, view: View?, position: Int, id: Long) {
                updatePreview(choices[position].id)
            }
            override fun onNothingSelected(parent: AdapterView<*>?) {}
        }
        updatePreview(choices[0].id)
        cancel.setOnClickListener { finish() }
        save.setOnClickListener {
            save.isEnabled = false
            cancel.isEnabled = false
            picker.isEnabled = false
            val id = choices[picker.selectedItemPosition].id
            later({ commitSaveLogin(token, id) }) { done ->
                if (done.isSuccess) {
                    committed = true
                    setResult(RESULT_OK)
                    finish()
                } else {
                    save.isEnabled = true
                    cancel.isEnabled = true
                    picker.isEnabled = true
                    problem.setText(R.string.native_failed)
                }
            }
        }
    }

    private fun askUnlock(choices: List<LockedVault>) {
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
                if (chosenId == id && ready.getOrNull() == true) finger.visibility = View.VISIBLE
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
            button.isEnabled = false
            picker.isEnabled = false
            finger.isEnabled = false
            unlockWithFinger(id, getString(R.string.native_unlock)) { result ->
                if (isDestroyed || isFinishing) return@unlockWithFinger
                when (result) {
                    Finger.DONE -> later({
                        val preview = previewSaveLogin(token, id)
                        if (preview.isUpdate) true else {
                            commitSaveLogin(token, id)
                            false
                        }
                    }) { done ->
                        if (done.isSuccess) {
                            if (done.getOrNull() == true) {
                                chooseVault(listOf(choices[picker.selectedItemPosition]))
                            } else {
                                committed = true
                                setResult(RESULT_OK)
                                finish()
                            }
                        } else {
                            button.isEnabled = true
                            picker.isEnabled = true
                            finger.isEnabled = true
                            problem.setText(R.string.native_failed)
                        }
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
                val preview = previewSaveLogin(token, id)
                if (preview.isUpdate) true else {
                    commitSaveLogin(token, id)
                    false
                }
            }) { done ->
                button.isEnabled = true
                picker.isEnabled = true
                finger.isEnabled = true
                when (done.exceptionOrNull()) {
                    null -> {
                        if (done.getOrNull() == true) {
                            chooseVault(listOf(choices[picker.selectedItemPosition]))
                        } else {
                            committed = true
                            setResult(RESULT_OK)
                            finish()
                        }
                    }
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

    private fun say(text: Int) {
        setContentView(R.layout.say)
        findViewById<TextView>(R.id.text).setText(text)
        findViewById<Button>(R.id.close).setOnClickListener { finish() }
    }
}
