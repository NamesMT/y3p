package app.y3p.read

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.net.Uri
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Parcel
import android.os.ParcelFileDescriptor
import app.y3p.rust.takeAnswer
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.DataInputStream
import java.io.DataOutputStream
import java.util.UUID
import kotlin.concurrent.thread

/** A frame at a time. No file contents, passwords or pixels in Binder messages. */
class Reader(
    private val activity: Activity,
    private val call: MethodCall,
    private val result: MethodChannel.Result,
    private val finished: (Reader) -> Unit,
) : ServiceConnection {
    val token = call.argument<Number>("token")!!.toLong()
    private val source = call.argument<String>("source")!!
    private val main = Handler(Looper.getMainLooper())
    private var bound = false
    private var ended = false
    private var socket: ParcelFileDescriptor? = null
    private lateinit var input: DataInputStream
    private lateinit var output: DataOutputStream
    private var scanner: Scanner? = null
    private val timeout = Runnable { finish("Slow") }

    fun start() {
        main.postDelayed(timeout, 30000)
        bound = runCatching {
            activity.bindIsolatedService(
                Intent(activity, ReaderService::class.java), Context.BIND_AUTO_CREATE,
                UUID.randomUUID().toString().replace("-", ""), activity.mainExecutor, this,
            )
        }.getOrDefault(false)
        if (!bound) finish("Failed")
    }

    fun finish(answer: String? = null) {
        if (ended) return
        ended = true
        main.removeCallbacks(timeout)
        scanner?.close()
        socket?.close()
        if (bound) activity.unbindService(this)
        finished(this)
        result.success(answer)
    }

    override fun onServiceDisconnected(name: ComponentName) {
        // The reader exits as soon as it has written the answer. The socket reports an early exit.
        if (socket == null) finish("Failed")
    }

    override fun onServiceConnected(name: ComponentName, service: IBinder) {
        if (ended) return
        runCatching {
            val (local, remote) = ParcelFileDescriptor.createSocketPair()
            socket = local
            input = DataInputStream(ParcelFileDescriptor.AutoCloseInputStream(local))
            output = DataOutputStream(ParcelFileDescriptor.AutoCloseOutputStream(local))
            remote.use {
                val parcel = Parcel.obtain()
                try {
                    remote.writeToParcel(parcel, 0)
                    check(service.transact(START, parcel, null, IBinder.FLAG_ONEWAY))
                } finally {
                    parcel.recycle()
                }
            }
            if (source == "camera") {
                main.removeCallbacks(timeout)
                scanner = Scanner(activity, ::send, ::finish).also { it.show() }
            } else send(null, 0, 0)
        }.onFailure { finish("Failed") }
    }

    private fun send(frame: ByteArray?, width: Int, height: Int) {
        if (ended) return
        main.removeCallbacks(timeout)
        main.postDelayed(timeout, 30000)
        thread {
            val answer = runCatching {
                val password = call.argument<String>("password")
                val file = call.argument<String>("file")
                val data = frame ?: call.argument<String>("links")?.toByteArray() ?:
                    activity.contentResolver.openInputStream(Uri.parse(file))!!.use { stream ->
                        readBounded(stream, MAX_FILE) ?: return@runCatching "TooLarge"
                    }
                fun write(bytes: ByteArray) {
                    try {
                        output.writeInt(bytes.size)
                        output.write(bytes)
                    } finally {
                        bytes.fill(0)
                    }
                }
                output.writeUTF(source)
                if (frame != null) {
                    output.writeInt(width)
                    output.writeInt(height)
                }
                write(data)
                if (source == "file") {
                    output.writeBoolean(password != null)
                    if (password != null) write(password.toByteArray())
                }
                val size = input.readInt()
                if (size == 0 && frame != null) return@runCatching null
                require(size in 1..128 * 1024 * 1024)
                val bytes = ByteArray(size)
                input.readFully(bytes)
                try {
                    takeAnswer(token, source, bytes, file?.endsWith(".json", true) == true,
                        password != null, call.argument<Boolean>("again") == true)
                } finally {
                    bytes.fill(0)
                }
            }.getOrDefault("Failed")
            main.post {
                if (!ended) {
                    main.removeCallbacks(timeout)
                    if (answer == null) scanner?.next() else finish(answer)
                }
            }
        }
    }
}
