package app.y3p

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.io.ByteArrayOutputStream
import kotlin.concurrent.thread

private const val OPEN = 1

/** `MAX_LOCAL_FILE_BYTES` of the core */
private const val MOST_BYTES = 16 * 1024 * 1024

class MainActivity : FlutterActivity() {
    private var opening: MethodChannel.Result? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // What is open is not in the pictures of the recent apps.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            setRecentsScreenshotEnabled(false)
        } else {
            window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
    }

    override fun getDartEntrypointArgs(): List<String> = listOf(noBackupFilesDir.path)

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(flutterEngine.dartExecutor, "app.y3p/files").setMethodCallHandler { call, result ->
            if (call.method != "open") {
                result.notImplemented()
            } else {
                opening?.success(null)
                opening = result
                val open = Intent(Intent.ACTION_OPEN_DOCUMENT)
                    .addCategory(Intent.CATEGORY_OPENABLE)
                    .setType("*/*")
                @Suppress("DEPRECATION")
                startActivityForResult(open, OPEN)
            }
        }
    }

    @Deprecated("FlutterActivity is no ComponentActivity")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != OPEN) return
        val result = opening ?: return
        opening = null
        val file = data?.data?.takeIf { resultCode == Activity.RESULT_OK } ?: return result.success(null)
        thread {
            val bytes = runCatching { read(file) }.getOrNull()
            runOnUiThread {
                if (bytes != null) result.success(bytes) else result.error("unreadable", null, null)
            }
        }
    }

    private fun read(file: Uri): ByteArray? = contentResolver.openInputStream(file)?.use { input ->
        val all = ByteArrayOutputStream()
        val part = ByteArray(64 * 1024)
        var count = input.read(part)
        while (count >= 0 && all.size() <= MOST_BYTES) {
            all.write(part, 0, count)
            count = input.read(part)
        }
        all.toByteArray().takeIf { it.size <= MOST_BYTES }
    }
}
