@file:Suppress("DEPRECATION")

package app.y3p.read

import android.app.Activity
import android.app.Dialog
import android.graphics.ImageFormat
import android.hardware.Camera
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import app.y3p.R
import app.y3p.inChosenLanguage

/** The first plane of NV21 is brightness, one byte per pixel, without padding. */
internal class Scanner(
    private val activity: Activity,
    private val send: (ByteArray, Int, Int) -> Unit,
    private val finish: (String?) -> Unit,
) : SurfaceHolder.Callback {
    private val dialog = Dialog(activity, android.R.style.Theme_Material_NoActionBar)
    private var camera: Camera? = null

    fun show() {
        val words = activity.inChosenLanguage()
        val preview = SurfaceView(activity)
        preview.contentDescription = words.getString(R.string.scan_hold)
        preview.holder.addCallback(this)
        dialog.window?.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        dialog.setContentView(LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            addView(preview, LinearLayout.LayoutParams(-1, 0, 1f))
            addView(Button(activity).apply {
                text = words.getString(R.string.scan_stop)
                setOnClickListener { finish(null) }
            }, -1, -2)
        })
        dialog.setOnCancelListener { finish(null) }
        dialog.show()
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        runCatching {
            val info = Camera.CameraInfo()
            val id = (0 until Camera.getNumberOfCameras()).firstOrNull {
                Camera.getCameraInfo(it, info)
                info.facing == Camera.CameraInfo.CAMERA_FACING_BACK
            } ?: 0
            Camera.getCameraInfo(id, info)
            val device = Camera.open(id)
            camera = device
            val rotation = activity.windowManager.defaultDisplay.rotation * 90
            val front = info.facing == Camera.CameraInfo.CAMERA_FACING_FRONT
            val angle = if (front) -info.orientation else info.orientation
            device.setDisplayOrientation((angle - rotation + 720) % 360)
            device.parameters = device.parameters.apply {
                val size = supportedPreviewSizes.minBy { kotlin.math.abs(it.width * it.height - 1280 * 720) }
                setPreviewSize(size.width, size.height)
                previewFormat = ImageFormat.NV21
                if (Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE in supportedFocusModes) {
                    focusMode = Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE
                }
            }
            device.setPreviewDisplay(holder)
            device.setErrorCallback { _, _ -> finish("Camera") }
            device.startPreview()
            next()
        }.onFailure { finish("Camera") }
    }

    fun next() {
        camera?.setOneShotPreviewCallback { bytes, device ->
            if (camera === device) {
                val size = device.parameters.previewSize
                send(bytes.copyOf(size.width * size.height), size.width, size.height)
            }
        }
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = Unit

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        if (camera != null) finish(null)
    }

    fun close() {
        camera?.release()
        camera = null
        dialog.dismiss()
    }
}
