package app.y3p.passkey

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Build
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
import android.window.OnBackInvokedDispatcher
import androidx.annotation.RequiresApi
import androidx.credentials.CreatePublicKeyCredentialRequest
import androidx.credentials.CreatePublicKeyCredentialResponse
import androidx.credentials.GetCredentialResponse
import androidx.credentials.GetPublicKeyCredentialOption
import androidx.credentials.PublicKeyCredential
import androidx.credentials.exceptions.CreateCredentialCancellationException
import androidx.credentials.exceptions.CreateCredentialUnknownException
import androidx.credentials.exceptions.GetCredentialCancellationException
import androidx.credentials.exceptions.GetCredentialUnknownException
import androidx.credentials.exceptions.domerrors.InvalidStateError
import androidx.credentials.exceptions.publickeycredential.CreatePublicKeyCredentialDomException
import androidx.credentials.provider.BeginGetCredentialRequest
import androidx.credentials.provider.BeginGetCredentialResponse
import androidx.credentials.provider.PendingIntentHandler
import app.y3p.Finger
import app.y3p.R
import app.y3p.hasFinger
import app.y3p.inChosenLanguage
import app.y3p.openWithFinger
import app.y3p.rust.LockedVault
import app.y3p.rust.PasskeyOption
import app.y3p.rust.Problem
import app.y3p.rust.createPasskey
import app.y3p.rust.fingerprint
import app.y3p.rust.isOpen
import app.y3p.rust.lockedVaults
import app.y3p.rust.passkeyRpId
import app.y3p.rust.passkeysForGet
import app.y3p.rust.previewCreatePasskey
import app.y3p.rust.signInPasskey
import app.y3p.rust.start
import app.y3p.rust.unlock
import app.y3p.rust.vaults
import app.y3p.rust.writableOpenVaults
import app.y3p.unlockWithFinger
import kotlin.concurrent.thread

internal const val ACTION_UNLOCK_GET = "app.y3p.passkey.UNLOCK_GET"
internal const val ACTION_GET = "app.y3p.passkey.GET"
internal const val ACTION_CREATE = "app.y3p.passkey.CREATE"
internal const val EXTRA_VAULT = "vault"
internal const val EXTRA_ENTRY = "entry"

@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
class PasskeyActivity : Activity() {
    private var finishedWithResult = false
    @Volatile private var userCancelled = false
    @Volatile private var saving = false

    override fun attachBaseContext(context: Context) = super.attachBaseContext(context.inChosenLanguage())

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        // Without it, going back while a passkey is being saved would lose the answer for the website.
        onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, ::cancel)
        val action = intent.action ?: return cancel()
        later({ start(noBackupFilesDir.path) }) { started ->
            if (started.isFailure) return@later fail(action, R.string.native_failed)
            when (action) {
                ACTION_UNLOCK_GET -> handleUnlockGet()
                ACTION_GET -> handleGet()
                ACTION_CREATE -> handleCreate()
                else -> cancel()
            }
        }
    }

    private fun <T> later(work: () -> T, then: (Result<T>) -> Unit) {
        thread {
            val done = runCatching(work)
            runOnUiThread { if (!isDestroyed && !isFinishing) then(done) }
        }
    }

    private fun handleUnlockGet() {
        val request = PendingIntentHandler.retrieveBeginGetCredentialRequest(intent) ?: return cancel()
        val callerKind = inspectCaller(request.callingAppInfo)
        val browserOrigin = (callerKind as? CallerKind.Browser)?.origin
        if (callerKind is CallerKind.Refused) return cancel()
        later({ isOpen() to vaults() }) { done ->
            val (open, all) = done.getOrElse { return@later cancel() }
            if (open) {
                finishUnlockGet(request, browserOrigin)
            } else if (all.isEmpty()) {
                cancel()
            } else {
                askUnlock(all, null) { finishUnlockGet(request, browserOrigin) }
            }
        }
    }

    private fun finishUnlockGet(request: BeginGetCredentialRequest, browserOrigin: String?) {
        later({
            val entries = buildGetEntries(request, browserOrigin)
            entries to if (entries.isEmpty()) lockedVaults() else emptyList()
        }) { done ->
            val (entries, locked) = done.getOrElse { return@later cancel() }
            if (entries.isEmpty() && locked.isNotEmpty()) {
                askUnlock(locked, null) { finishUnlockGet(request, browserOrigin) }
                return@later
            }
            val result = Intent()
            PendingIntentHandler.setBeginGetCredentialResponse(
                result,
                BeginGetCredentialResponse(credentialEntries = entries),
            )
            finishedWithResult = true
            setResult(RESULT_OK, result)
            finish()
        }
    }

    private fun handleGet() {
        val vault = intent.getStringExtra(EXTRA_VAULT) ?: return cancel()
        val entry = intent.getStringExtra(EXTRA_ENTRY) ?: return cancel()
        val request = PendingIntentHandler.retrieveProviderGetCredentialRequest(intent) ?: return cancel()
        val option = request.credentialOptions.filterIsInstance<GetPublicKeyCredentialOption>().firstOrNull()
            ?: return cancel()
        val callerKind = inspectCaller(request.callingAppInfo)
        val browserOrigin = (callerKind as? CallerKind.Browser)?.origin
        if (callerKind is CallerKind.Refused) return fail(ACTION_GET, R.string.native_failed)
        later({
            val selected = passkeysForGet(option.requestJson, browserOrigin).firstOrNull { it.vault == vault && it.entry == entry }
            val locked = if (selected == null) lockedVaults().filter { it.id == vault } else emptyList()
            selected to locked
        }) { done ->
            val (selected, locked) = done.getOrNull() ?: return@later fail(ACTION_GET, R.string.native_failed)
            if (selected != null) {
                confirmGet(request.callingAppInfo, option, selected)
            } else if (locked.isNotEmpty()) {
                askUnlock(locked, vault) { handleGet() }
            } else {
                fail(ACTION_GET, R.string.native_failed)
            }
        }
    }

    private fun confirmGet(
        callingAppInfo: androidx.credentials.provider.CallingAppInfo,
        option: GetPublicKeyCredentialOption,
        selected: PasskeyOption,
    ) {
        setContentView(R.layout.passkey_confirm)
        val callerKind = inspectCaller(callingAppInfo)
        findViewById<TextView>(R.id.title).setText(R.string.sitePasskeys_signInTitle)
        findViewById<TextView>(R.id.site).text = when (callerKind) {
            is CallerKind.Browser -> callerKind.origin.removeSuffix("/")
            CallerKind.NativeApp -> getString(R.string.native_passkeyApp, selected.rpId, callingAppInfo.packageName)
            CallerKind.Refused -> return fail(ACTION_GET, R.string.native_failed)
        }
        findViewById<TextView>(R.id.account).text = selected.userName.ifEmpty { selected.displayName }
        val problem = findViewById<TextView>(R.id.problem)
        val cancelBtn = findViewById<Button>(R.id.cancel)
        val confirmBtn = findViewById<Button>(R.id.confirm).apply { setText(R.string.common_continue) }
        cancelBtn.setOnClickListener { cancel() }
        fun perform(
            password: String? = null,
            fingerSecret: ByteArray? = null,
            fingerLocks: ULong? = null,
            onError: ((Int) -> Unit)? = null,
        ) {
            if (onError == null) {
                cancelBtn.isEnabled = false
                confirmBtn.isEnabled = false
                problem.text = ""
            }
            later({
                try {
                    val caller = resolveCaller(callingAppInfo, selected.rpId, option.clientDataHash)
                        ?: throw IllegalStateException("caller")
                    signInPasskey(
                        selected.vault,
                        selected.entry,
                        option.requestJson,
                        caller,
                        password,
                        fingerSecret,
                        fingerLocks,
                    )
                } finally {
                    fingerSecret?.fill(0)
                }
            }) { done ->
                if (onError == null) {
                    cancelBtn.isEnabled = true
                    confirmBtn.isEnabled = true
                }
                val err = done.exceptionOrNull()
                if (err == null) {
                    val response = GetCredentialResponse(PublicKeyCredential(done.getOrThrow()))
                    val result = Intent()
                    PendingIntentHandler.setGetCredentialResponse(result, response)
                    finishedWithResult = true
                    setResult(RESULT_OK, result)
                    finish()
                } else if (err is Problem.Locked) {
                    askLockKey(selected.vault, selected.rpId) { pw, secret, locks, retryError ->
                        perform(pw, secret, locks, retryError)
                    }
                } else {
                    val text = when (err) {
                        is IllegalStateException -> R.string.native_passkeyFetchFailed
                        is Problem.WrongCredential -> R.string.lock_wrong
                        is Problem.TooSoon -> R.string.native_busy
                        else -> R.string.native_failed
                    }
                    if (onError != null) onError(text) else problem.setText(text)
                }
            }
        }
        confirmBtn.setOnClickListener {
            if (selected.isLocked) {
                askLockKey(selected.vault, selected.rpId) { pw, secret, locks, onError ->
                    perform(pw, secret, locks, onError)
                }
            } else {
                perform()
            }
        }
    }

    private fun handleCreate() {
        val request = PendingIntentHandler.retrieveProviderCreateCredentialRequest(intent) ?: return cancel()
        val calling = request.callingRequest as? CreatePublicKeyCredentialRequest ?: return cancel()
        val callerKind = inspectCaller(request.callingAppInfo)
        val browserOrigin = (callerKind as? CallerKind.Browser)?.origin
        if (callerKind is CallerKind.Refused) return fail(ACTION_CREATE, R.string.native_failed)
        val requestedVault = intent.getStringExtra(EXTRA_VAULT)
        later({
            val open = writableOpenVaults()
            val locked = lockedVaults()
            Triple(open, locked, if (open.isEmpty() && locked.isEmpty()) vaults() else emptyList())
        }) { done ->
            val (open, locked, _) = done.getOrElse { return@later fail(ACTION_CREATE, R.string.native_failed) }
            if (requestedVault == null && locked.isNotEmpty()) {
                askUnlock(locked, null) { unlocked ->
                    confirmCreate(request.callingAppInfo, calling, browserOrigin, unlocked)
                }
                return@later
            }
            val chosen = open.firstOrNull { requestedVault == null || it.id == requestedVault }
            if (chosen != null) {
                confirmCreate(request.callingAppInfo, calling, browserOrigin, chosen)
            } else if (locked.isNotEmpty()) {
                askUnlock(locked, requestedVault) { unlocked ->
                    confirmCreate(request.callingAppInfo, calling, browserOrigin, unlocked)
                }
            } else {
                fail(ACTION_CREATE, R.string.native_failed)
            }
        }
    }

    private fun confirmCreate(
        callingAppInfo: androidx.credentials.provider.CallingAppInfo,
        calling: CreatePublicKeyCredentialRequest,
        browserOrigin: String?,
        vault: LockedVault,
    ) {
        later({ previewCreatePasskey(vault.id, calling.requestJson, browserOrigin) }) { done ->
            val preview = done.getOrElse { return@later fail(ACTION_CREATE, R.string.native_failed) }
            if (preview.alreadyExcluded) {
                val result = Intent()
                PendingIntentHandler.setCreateCredentialException(
                    result,
                    CreatePublicKeyCredentialDomException(InvalidStateError(), getString(R.string.sitePasskeys_existsTitle)),
                )
                finishedWithResult = true
                setResult(RESULT_OK, result)
                finish()
                return@later
            }
            setContentView(R.layout.passkey_confirm)
            val callerKind = inspectCaller(callingAppInfo)
            findViewById<TextView>(R.id.title).setText(R.string.sitePasskeys_createTitle)
            findViewById<TextView>(R.id.site).text = when (callerKind) {
                is CallerKind.Browser -> callerKind.origin.removeSuffix("/")
                CallerKind.NativeApp -> getString(R.string.native_passkeyApp, preview.rpId, callingAppInfo.packageName)
                CallerKind.Refused -> return@later fail(ACTION_CREATE, R.string.native_failed)
            }
            findViewById<TextView>(R.id.account).text = preview.userName.ifEmpty { preview.displayName }
            if (preview.existingName != null) {
                findViewById<TextView>(R.id.warning).apply {
                    visibility = View.VISIBLE
                    setText(R.string.sitePasskeys_another)
                }
            }
            val problem = findViewById<TextView>(R.id.problem)
            val cancelBtn = findViewById<Button>(R.id.cancel)
            val confirmBtn = findViewById<Button>(R.id.confirm).apply { setText(R.string.sitePasskeys_create) }
            cancelBtn.setOnClickListener { cancel() }
            fun perform(
                password: String? = null,
                fingerSecret: ByteArray? = null,
                fingerLocks: ULong? = null,
                onError: ((Int) -> Unit)? = null,
            ) {
                if (onError == null) {
                    cancelBtn.isEnabled = false
                    confirmBtn.isEnabled = false
                    problem.text = ""
                }
                later({
                    try {
                        val rpId = passkeyRpId(calling.requestJson, browserOrigin, true)
                        val caller = resolveCaller(callingAppInfo, rpId, calling.clientDataHash)
                            ?: throw IllegalStateException("caller")
                        if (userCancelled || isDestroyed || isFinishing) {
                            throw java.util.concurrent.CancellationException()
                        }
                        saving = true
                        createPasskey(vault.id, calling.requestJson, caller, password, fingerSecret, fingerLocks)
                    } finally {
                        saving = false
                        fingerSecret?.fill(0)
                    }
                }) { created ->
                    if (onError == null) {
                        cancelBtn.isEnabled = true
                        confirmBtn.isEnabled = true
                    }
                    val err = created.exceptionOrNull()
                    if (err == null) {
                        val response = CreatePublicKeyCredentialResponse(created.getOrThrow())
                        val result = Intent()
                        PendingIntentHandler.setCreateCredentialResponse(result, response)
                        finishedWithResult = true
                        setResult(RESULT_OK, result)
                        finish()
                    } else if (err is Problem.AlreadyExists) {
                        val result = Intent()
                        PendingIntentHandler.setCreateCredentialException(
                            result,
                            CreatePublicKeyCredentialDomException(InvalidStateError(), getString(R.string.sitePasskeys_existsTitle)),
                        )
                        finishedWithResult = true
                        setResult(RESULT_OK, result)
                        finish()
                    } else if (err is Problem.Locked) {
                        askLockKey(vault.id, preview.rpId) { pw, secret, locks, retryError ->
                            perform(pw, secret, locks, retryError)
                        }
                    } else {
                        val text = when (err) {
                            is IllegalStateException -> R.string.native_passkeyFetchFailed
                            is Problem.WrongCredential -> R.string.lock_wrong
                            is Problem.TooSoon -> R.string.native_busy
                            else -> R.string.native_failed
                        }
                        if (onError != null) onError(text) else problem.setText(text)
                    }
                }
            }
            confirmBtn.setOnClickListener { perform() }
        }
    }

    private fun askLockKey(
        vault: String,
        rpId: String,
        attempt: (password: String?, fingerSecret: ByteArray?, fingerLocks: ULong?, onError: (Int) -> Unit) -> Unit,
    ) {
        setContentView(R.layout.unlock)
        findViewById<Spinner>(R.id.vault).visibility = View.GONE
        val typed = findViewById<EditText>(R.id.password)
        val button = findViewById<Button>(R.id.unlock).apply { setText(R.string.common_continue) }
        val finger = findViewById<Button>(R.id.finger)
        val problem = findViewById<TextView>(R.id.problem)
        fun showError(text: Int) {
            button.isEnabled = true
            finger.isEnabled = true
            problem.setText(text)
        }
        later({ hasFinger() && fingerprint(vault) != null }) { ready ->
            if (ready.getOrNull() == true) finger.visibility = View.VISIBLE
        }
        finger.setOnClickListener {
            if (!button.isEnabled) return@setOnClickListener
            button.isEnabled = false
            finger.isEnabled = false
            problem.text = ""
            openWithFinger(
                vault = vault,
                title = getString(R.string.sitePasskeys_confirmYou),
                about = rpId,
                done = { result ->
                    if (isDestroyed || isFinishing) return@openWithFinger
                    when (result) {
                        Finger.DONE -> {}
                        Finger.OVER -> {
                            button.isEnabled = true
                            finger.isEnabled = true
                            finger.visibility = View.GONE
                            problem.setText(R.string.native_fingerOver)
                        }
                        Finger.NO -> {
                            button.isEnabled = true
                            finger.isEnabled = true
                        }
                        Finger.FAILED -> showError(R.string.native_failed)
                    }
                },
                use = { secret, locks ->
                    val copy = secret.copyOf()
                    runOnUiThread {
                        if (isDestroyed || isFinishing) {
                            copy.fill(0)
                        } else {
                            attempt(null, copy, locks, ::showError)
                        }
                    }
                },
            )
        }
        fun submit() {
            if (!button.isEnabled) return
            button.isEnabled = false
            finger.isEnabled = false
            problem.text = ""
            val text = typed.text.toString()
            typed.text.clear()
            attempt(text, null, null, ::showError)
        }
        button.setOnClickListener { submit() }
        typed.setOnEditorActionListener { _, action, _ -> (action == EditorInfo.IME_ACTION_DONE).also { if (it) submit() } }
        typed.requestFocus()
    }

    private fun askUnlock(
        all: List<LockedVault>,
        requested: String?,
        after: (LockedVault) -> Unit,
    ) {
        val choices = all.filter { requested == null || it.id == requested }
        if (choices.isEmpty()) return fail(intent.action ?: ACTION_GET, R.string.native_failed)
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
            val selected = choices[picker.selectedItemPosition]
            unlockWithFinger(selected.id, getString(R.string.native_unlock)) { result ->
                if (isDestroyed || isFinishing) return@unlockWithFinger
                when (result) {
                    Finger.DONE -> after(selected)
                    Finger.OVER -> {
                        finger.visibility = View.GONE
                        problem.setText(R.string.native_fingerOver)
                    }
                    Finger.NO -> {}
                    Finger.FAILED -> problem.setText(R.string.native_failed)
                }
            }
        }
        fun open() {
            if (!button.isEnabled) return
            button.isEnabled = false
            finger.isEnabled = false
            picker.isEnabled = false
            problem.text = ""
            val selected = choices[picker.selectedItemPosition]
            val text = typed.text.toString()
            typed.text.clear()
            later({ unlock(selected.id, text) }) { done ->
                button.isEnabled = true
                finger.isEnabled = true
                picker.isEnabled = true
                when (done.exceptionOrNull()) {
                    null -> after(selected)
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

    private fun fail(action: String, text: Int) {
        val result = Intent()
        if (action == ACTION_CREATE) {
            PendingIntentHandler.setCreateCredentialException(result, CreateCredentialUnknownException())
        } else {
            PendingIntentHandler.setGetCredentialException(result, GetCredentialUnknownException())
        }
        finishedWithResult = true
        setResult(RESULT_OK, result)
        setContentView(R.layout.say)
        findViewById<TextView>(R.id.text).setText(text)
        findViewById<Button>(R.id.close).setOnClickListener { finish() }
    }

    private fun cancel() {
        if (saving) return
        userCancelled = true
        if (!finishedWithResult) {
            if (intent.action == ACTION_UNLOCK_GET) {
                setResult(RESULT_CANCELED)
            } else {
                val result = Intent()
                if (intent.action == ACTION_CREATE) {
                    PendingIntentHandler.setCreateCredentialException(result, CreateCredentialCancellationException())
                } else {
                    PendingIntentHandler.setGetCredentialException(result, GetCredentialCancellationException())
                }
                setResult(RESULT_OK, result)
            }
            finishedWithResult = true
        }
        finish()
    }
}
