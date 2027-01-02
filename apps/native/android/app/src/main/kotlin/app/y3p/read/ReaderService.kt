package app.y3p.read

import android.app.Service
import android.content.Intent
import android.graphics.BitmapFactory
import android.os.Binder
import android.os.IBinder
import android.os.Parcel
import android.os.ParcelFileDescriptor
import android.os.Process
import app.y3p.read.rust.NoPicture
import app.y3p.read.rust.noPicture
import app.y3p.read.rust.readFile
import app.y3p.read.rust.readFrame
import app.y3p.read.rust.readLinks
import app.y3p.read.rust.readPhoto
import java.io.DataInputStream
import java.io.DataOutputStream
import kotlin.concurrent.thread

internal const val START = IBinder.FIRST_CALL_TRANSACTION
internal const val MAX_FILE = 16 * 1024 * 1024

/** One socket per isolated process. It never gets a document URI or access to the vaults. */
class ReaderService : Service() {
    override fun onBind(intent: Intent) = object : Binder() {
        override fun onTransact(code: Int, data: Parcel, reply: Parcel?, flags: Int): Boolean {
            if (code != START) return super.onTransact(code, data, reply, flags)
            val socket = ParcelFileDescriptor.CREATOR.createFromParcel(data)
            thread {
                try {
                    socket.use { serve(it) }
                } finally {
                    Process.killProcess(Process.myPid())
                }
            }
            return true
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        Process.killProcess(Process.myPid())
    }

    private fun serve(socket: ParcelFileDescriptor) {
        val input = DataInputStream(ParcelFileDescriptor.AutoCloseInputStream(socket))
        val output = DataOutputStream(ParcelFileDescriptor.AutoCloseOutputStream(socket))
        fun bytes() = ByteArray(input.readInt().also { require(it in 0..MAX_FILE) }).also(input::readFully)
        while (true) {
            val answer = when (input.readUTF()) {
                "links" -> readLinks(bytes())
                "file" -> readFile(bytes(), if (input.readBoolean()) bytes() else null)
                "picture" -> picture(bytes())
                "camera" -> {
                    val width = input.readInt().toUInt()
                    val height = input.readInt().toUInt()
                    readFrame(bytes(), width, height, width, false)
                }
                else -> return
            }
            output.writeInt(answer?.size ?: 0)
            if (answer != null) {
                output.write(answer)
                return
            }
        }
    }
}

private fun picture(bytes: ByteArray): ByteArray {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    val width = bounds.outWidth
    val height = bounds.outHeight
    if (width <= 0 || height <= 0) return noPicture(NoPicture.OTHER_KIND)
    if (maxOf(width, height) > 7680 || width * height > 7680 * 4320) return noPicture(NoPicture.TOO_LARGE)
    val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return noPicture(NoPicture.DAMAGED)
    val grey = ByteArray(width * height)
    val row = IntArray(width)
    for (y in 0 until height) {
        bitmap.getPixels(row, 0, width, 0, y, width, 1)
        for (x in row.indices) {
            val pixel = row[x]
            val alpha = pixel ushr 24
            val light = ((pixel shr 16 and 255) * 77 + (pixel shr 8 and 255) * 150 + (pixel and 255) * 29) shr 8
            grey[y * width + x] = (255 - alpha + light * alpha / 255).toByte()
        }
    }
    bitmap.recycle()
    return readPhoto(grey, width.toUInt(), height.toUInt(), false)
}
