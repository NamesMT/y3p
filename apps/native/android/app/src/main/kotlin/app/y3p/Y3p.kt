package app.y3p

import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Configuration
import android.net.ConnectivityManager
import android.net.Network
import app.y3p.rust.networkAvailable
import app.y3p.rust.screenOff
import app.y3p.rust.setHttpBridge
import java.util.Locale

/** One for the app and everything that fills in: they share the open vaults. */
class Y3p : Application() {
    override fun onCreate() {
        super.onCreate()
        if (android.os.Process.isIsolated()) return
        setHttpBridge(AndroidHttpBridge(this))
        runCatching {
            val connectivity = getSystemService(ConnectivityManager::class.java) ?: return@runCatching
            connectivity.registerDefaultNetworkCallback(
                object : ConnectivityManager.NetworkCallback() {
                    override fun onAvailable(network: Network) = networkAvailable()
                },
            )
        }
        registerReceiver(
            object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) = screenOff()
            },
            IntentFilter(Intent.ACTION_SCREEN_OFF),
        )
    }
}

private const val LANGUAGE = "language"

private val Context.chosen get() = getSharedPreferences("y3p", Context.MODE_PRIVATE)

/** Dart says which one the user has chosen, so that what is not in Dart speaks the same. `null`: that of the phone. */
fun Context.keepLanguage(tag: String?) = chosen.edit().putString(LANGUAGE, tag).apply()

/** With the texts of that language. */
fun Context.inChosenLanguage(): Context {
    val tag = chosen.getString(LANGUAGE, null) ?: return this
    val wanted = Configuration(resources.configuration).apply { setLocale(Locale.forLanguageTag(tag)) }
    return createConfigurationContext(wanted)
}
