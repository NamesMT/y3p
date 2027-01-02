package app.y3p

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.os.SystemClock
import app.y3p.rust.clearAfter

private const val OURS = "app.y3p.copied"
private val main = Handler(Looper.getMainLooper())

/** Copies a secret, and clears it after the time that the user chose. */
fun Context.copySecret(text: String) {
    val clip = ClipData.newPlainText("", text)
    clip.description.extras = PersistableBundle().apply {
        // Android shows no preview of it then. Before 13, only some keyboards know this name.
        putBoolean("android.content.extra.IS_SENSITIVE", true)
        putBoolean(OURS, true)
    }
    getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)

    val clear = Clear()
    val app = applicationContext
    val alarms = getSystemService(AlarmManager::class.java)
    val later = PendingIntent.getBroadcast(app, 0, Intent(app, Clear::class.java), PendingIntent.FLAG_IMMUTABLE)
    main.removeCallbacksAndMessages(OURS)
    alarms.cancel(later)
    val wait = clearAfter()?.times(1000L) ?: return
    main.postAtTime({ clear.onReceive(app, Intent()) }, OURS, SystemClock.uptimeMillis() + wait)
    // If Android ends the app before that. It comes late, but it comes.
    alarms.set(AlarmManager.ELAPSED_REALTIME, SystemClock.elapsedRealtime() + wait, later)
}

class Clear : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val clipboard = context.getSystemService(ClipboardManager::class.java)
        // While another app is in front, Android says nothing about it: then it is cleared whatever it is.
        val isOthers = clipboard.primaryClipDescription?.let { it.extras?.getBoolean(OURS) != true } ?: false
        if (!isOthers) clipboard.clearPrimaryClip()
    }
}
