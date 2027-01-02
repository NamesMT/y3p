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
import java.util.UUID

private const val OURS = "app.y3p.copied"
private val main = Handler(Looper.getMainLooper())

/** Copies a secret, and clears it after the time that the user chose. */
fun Context.copySecret(text: String) {
    val id = UUID.randomUUID().toString()
    val clip = ClipData.newPlainText("", text)
    clip.description.extras = PersistableBundle().apply {
        // Android shows no preview of it then. Before 13, only some keyboards know this name.
        putBoolean("android.content.extra.IS_SENSITIVE", true)
        putString(OURS, id)
    }
    val app = applicationContext
    val wait = clearAfter()?.times(1000L)
    val alarms = getSystemService(AlarmManager::class.java)
    val pending = app.getSharedPreferences(OURS, Context.MODE_PRIVATE)
    val previous = pending.getString(OURS, null)
    val intent = Intent(app, Clear::class.java).setAction(id)
    val later = PendingIntent.getBroadcast(app, 0, intent, PendingIntent.FLAG_IMMUTABLE)
    if (wait != null) {
        alarms.set(AlarmManager.ELAPSED_REALTIME, SystemClock.elapsedRealtime() + wait, later)
    }
    // A failed write must leave the previous clip and both of its timers alone.
    try {
        getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
    } catch (error: Exception) {
        alarms.cancel(later)
        throw error
    }
    pending.edit().putString(OURS, if (wait == null) null else id).apply()
    main.removeCallbacksAndMessages(OURS)
    if (wait != null) {
        main.postAtTime({ Clear().onReceive(app, intent) }, OURS, SystemClock.uptimeMillis() + wait)
    }
    if (previous != null) {
        val old = Intent(app, Clear::class.java).setAction(previous)
        val flags = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_NO_CREATE
        PendingIntent.getBroadcast(app, 0, old, flags)?.let { alarms.cancel(it) }
    }
}

class Clear : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val id = intent.action ?: return
        val pending = context.getSharedPreferences(OURS, Context.MODE_PRIVATE)
        if (pending.getString(OURS, null) != id) return
        pending.edit().remove(OURS).apply()
        main.removeCallbacksAndMessages(OURS)
        val clipboard = context.getSystemService(ClipboardManager::class.java)
        // While another app is in front, Android says nothing about it: then it is cleared whatever it is.
        val isOthers = clipboard.primaryClipDescription?.let { it.extras?.getString(OURS) != id } ?: false
        if (!isOthers) clipboard.clearPrimaryClip()
    }
}
