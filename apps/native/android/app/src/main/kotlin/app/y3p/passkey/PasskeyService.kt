package app.y3p.passkey

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.CancellationSignal
import android.os.OutcomeReceiver
import androidx.annotation.RequiresApi
import androidx.credentials.exceptions.ClearCredentialException
import androidx.credentials.exceptions.CreateCredentialException
import androidx.credentials.exceptions.CreateCredentialUnknownException
import androidx.credentials.exceptions.GetCredentialException
import androidx.credentials.exceptions.GetCredentialUnknownException
import androidx.credentials.provider.AuthenticationAction
import androidx.credentials.provider.BeginCreateCredentialRequest
import androidx.credentials.provider.BeginCreateCredentialResponse
import androidx.credentials.provider.BeginCreatePublicKeyCredentialRequest
import androidx.credentials.provider.BeginGetCredentialRequest
import androidx.credentials.provider.BeginGetCredentialResponse
import androidx.credentials.provider.BeginGetPublicKeyCredentialOption
import androidx.credentials.provider.CreateEntry
import androidx.credentials.provider.CredentialProviderService
import androidx.credentials.provider.ProviderClearCredentialStateRequest
import androidx.credentials.provider.PublicKeyCredentialEntry
import app.y3p.R
import app.y3p.inChosenLanguage
import app.y3p.rust.isOpen
import app.y3p.rust.lockedVaults
import app.y3p.rust.passkeysForGet
import app.y3p.rust.start
import app.y3p.rust.vaults
import app.y3p.rust.writableOpenVaults
import java.util.UUID
import java.util.concurrent.Executors

private val passkeyWork = Executors.newSingleThreadExecutor()

@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
class PasskeyService : CredentialProviderService() {
    override fun onBeginGetCredentialRequest(
        request: BeginGetCredentialRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<BeginGetCredentialResponse, GetCredentialException>,
    ) {
        passkeyWork.execute {
            if (cancellationSignal.isCanceled) return@execute
            val response = runCatching {
                val caller = inspectCaller(request.callingAppInfo)
                if (caller is CallerKind.Refused) return@runCatching BeginGetCredentialResponse()
                val browserOrigin = (caller as? CallerKind.Browser)?.origin
                start(noBackupFilesDir.path)
                val lang = inChosenLanguage()
                if (!isOpen()) {
                    if (vaults().isEmpty()) return@runCatching BeginGetCredentialResponse()
                    val action = AuthenticationAction(
                        title = lang.getString(R.string.native_unlock),
                        pendingIntent = passkeyPendingIntent(ACTION_UNLOCK_GET),
                    )
                    return@runCatching BeginGetCredentialResponse(authenticationActions = listOf(action))
                }
                val entries = buildGetEntries(request, browserOrigin)
                if (entries.isEmpty() && lockedVaults().isNotEmpty()) {
                    val action = AuthenticationAction(
                        title = lang.getString(R.string.native_unlock),
                        pendingIntent = passkeyPendingIntent(ACTION_UNLOCK_GET),
                    )
                    return@runCatching BeginGetCredentialResponse(authenticationActions = listOf(action))
                }
                BeginGetCredentialResponse(credentialEntries = entries)
            }
            if (cancellationSignal.isCanceled) return@execute
            response.fold(
                onSuccess = { callback.onResult(it) },
                onFailure = { callback.onError(GetCredentialUnknownException()) },
            )
        }
    }

    override fun onBeginCreateCredentialRequest(
        request: BeginCreateCredentialRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<BeginCreateCredentialResponse, CreateCredentialException>,
    ) {
        passkeyWork.execute {
            if (cancellationSignal.isCanceled) return@execute
            val response = runCatching {
                if (request !is BeginCreatePublicKeyCredentialRequest) {
                    return@runCatching BeginCreateCredentialResponse()
                }
                val caller = inspectCaller(request.callingAppInfo)
                if (caller is CallerKind.Refused) return@runCatching BeginCreateCredentialResponse()
                start(noBackupFilesDir.path)
                val lang = inChosenLanguage()
                if (!isOpen()) {
                    if (vaults().isEmpty()) return@runCatching BeginCreateCredentialResponse()
                    val entry = CreateEntry(
                        accountName = lang.getString(R.string.native_unlock),
                        pendingIntent = passkeyPendingIntent(ACTION_CREATE),
                    )
                    return@runCatching BeginCreateCredentialResponse(createEntries = listOf(entry))
                }
                val open = writableOpenVaults()
                val entries = buildList {
                    for (vault in open) {
                        val label = vault.name
                            ?: lang.getString(R.string.vault_unnamed, vault.number.toString().padStart(2, '0'))
                        add(
                            CreateEntry(
                                accountName = label,
                                pendingIntent = passkeyPendingIntent(ACTION_CREATE) {
                                    putExtra(EXTRA_VAULT, vault.id)
                                },
                            ),
                        )
                    }
                    if (lockedVaults().isNotEmpty()) {
                        add(
                            CreateEntry(
                                accountName = lang.getString(R.string.native_unlock),
                                pendingIntent = passkeyPendingIntent(ACTION_CREATE),
                            ),
                        )
                    }
                }
                BeginCreateCredentialResponse(createEntries = entries)
            }
            if (cancellationSignal.isCanceled) return@execute
            response.fold(
                onSuccess = { callback.onResult(it) },
                onFailure = { callback.onError(CreateCredentialUnknownException()) },
            )
        }
    }

    override fun onClearCredentialStateRequest(
        request: ProviderClearCredentialStateRequest,
        cancellationSignal: CancellationSignal,
        callback: OutcomeReceiver<Void?, ClearCredentialException>,
    ) {
        callback.onResult(null)
    }

}

@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
internal fun Context.buildGetEntries(
    request: BeginGetCredentialRequest,
    browserOrigin: String?,
): List<PublicKeyCredentialEntry> {
    val lang = inChosenLanguage()
    val entries = mutableListOf<PublicKeyCredentialEntry>()
    for (option in request.beginGetCredentialOptions) {
        if (option !is BeginGetPublicKeyCredentialOption) continue
        val options = runCatching { passkeysForGet(option.requestJson, browserOrigin) }.getOrNull()
            ?: continue
        for (item in options) {
            val user = item.userName.ifEmpty { item.displayName.ifEmpty { item.rpId } }
            val intent = passkeyPendingIntent(ACTION_GET) {
                putExtra(EXTRA_VAULT, item.vault)
                putExtra(EXTRA_ENTRY, item.entry)
            }
            entries += PublicKeyCredentialEntry.Builder(
                context = lang,
                username = user,
                pendingIntent = intent,
                beginGetPublicKeyCredentialOption = option,
            )
                .setDisplayName(item.displayName.ifEmpty { item.rpId })
                .setAutoSelectAllowed(false)
                .build()
        }
    }
    return entries
}

@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
internal fun Context.passkeyPendingIntent(action: String, extras: Intent.() -> Unit = {}): PendingIntent =
    PendingIntent.getActivity(
        this,
        0,
        Intent(this, PasskeyActivity::class.java)
            .setAction(action)
            .setIdentifier(UUID.randomUUID().toString())
            .apply(extras),
        PendingIntent.FLAG_MUTABLE,
    )
