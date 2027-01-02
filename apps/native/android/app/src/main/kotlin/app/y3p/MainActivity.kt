package app.y3p

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.WindowManager
import app.y3p.rust.Secret
import app.y3p.rust.draftPassword
import app.y3p.rust.recoveryCode
import app.y3p.rust.secret
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import android.Manifest
import android.content.pm.PackageManager
import app.y3p.read.Reader
import app.y3p.read.matches
import app.y3p.read.readBounded
import app.y3p.rust.takePlain
import kotlin.concurrent.thread

private const val OPEN = 1
private const val CREATE = 2
private const val IMPORT = 3
private const val CAMERA = 4

/** `MAX_LOCAL_FILE_BYTES` of the core */
private const val MOST_BYTES = 16 * 1024 * 1024

class MainActivity : FlutterActivity() {
    private var reader: Reader? = null
    private var asking: Reader? = null

    /** Who waits for the file that the user chooses */
    private var choosing: MethodChannel.Result? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // What is open is not in the pictures of the recent apps.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            setRecentsScreenshotEnabled(false)
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }

    private fun host() = mapOf(
        "folder" to noBackupFilesDir.path,
        "deviceName" to (Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME) ?: Build.MODEL),
        "capabilities" to buildList {
            add("biometrics")
            add("screenshotControl")
            add("screenLock")
            if (packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) add("camera")
            if (packageManager.hasSystemFeature(PackageManager.FEATURE_PRINTING)) add("printing")
            val credentials = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE &&
                packageManager.hasSystemFeature(PackageManager.FEATURE_CREDENTIALS)
            if (credentials || packageManager.hasSystemFeature(PackageManager.FEATURE_AUTOFILL)) {
                add("androidAutofill")
            }
        },
    )

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(flutterEngine.dartExecutor, "app.y3p/system").setMethodCallHandler { call, result ->
            val finger = { done: Finger -> result.success(done.name) }
            when (call.method) {
                "host" -> result.success(host())
                "pick" -> choose(Intent(Intent.ACTION_OPEN_DOCUMENT), IMPORT, result)
                "read" -> {
                    reader?.finish()
                    val job = Reader(this, call, result) { done ->
                        if (reader === done) reader = null
                        if (asking === done) asking = null
                    }
                    reader = job
                    if (call.argument<String>("source") == "camera" &&
                        checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
                        asking = job
                        requestPermissions(arrayOf(Manifest.permission.CAMERA), CAMERA)
                    } else job.start()
                }
                "stop" -> {
                    if (reader?.token == call.arguments<Number>()?.toLong()) {
                        reader?.finish()
                    }
                    result.success(null)
                }
                "plain" -> answer(result) {
                    val file = Uri.parse(call.argument<String>("file"))
                    val bytes = takePlain(call.argument<Number>("token")!!.toLong())
                    try {
                        contentResolver.openOutputStream(file, "wt")!!.use { it.write(bytes) }
                        check(contentResolver.openInputStream(file)!!.use { matches(it, bytes) })
                        byteArrayOf()
                    } finally {
                        bytes.fill(0)
                    }
                }
                "open" -> choose(Intent(Intent.ACTION_OPEN_DOCUMENT), OPEN, result)
                // Gives where the new file is, for `write`.
                "create" -> {
                    val create = Intent(Intent.ACTION_CREATE_DOCUMENT)
                        .putExtra(Intent.EXTRA_TITLE, call.arguments<String>())
                    choose(create, CREATE, result)
                }
                "write" -> answer(result) { writeAndRead(call) }
                "screenshots" -> {
                    val flag = WindowManager.LayoutParams.FLAG_SECURE
                    if (call.arguments<Boolean>() == true) window.clearFlags(flag) else window.addFlags(flag)
                    result.success(null)
                }
                "copy" -> copy(result) {
                    secret(call.argument("vault")!!, call.argument("entry")!!, Secret.valueOf(call.argument("what")!!))
                }
                "copyRecoveryCode" -> copy(result) {
                    recoveryCode(call.argument("vault")!!, call.argument("entry")!!, call.argument("code")!!)
                }
                "copyFromDraft" -> copy(result) {
                    draftPassword(call.argument("vault")!!, call.argument("draft")!!)
                }
                "copyText" -> copy(result) { call.arguments<String>()!! }
                "language" -> {
                    keepLanguage(call.arguments())
                    result.success(null)
                }
                "print" -> {
                    val kit = Kit(
                        call.argument("title")!!,
                        call.argument("texts")!!,
                        call.argument("code")!!,
                        call.argument("squares")!!,
                        call.argument("size")!!,
                    )
                    printKit(kit)
                    result.success(null)
                }
                "hasFinger" -> result.success(hasFinger())
                "addFinger" -> addFinger(call.arguments<String>()!!, finger)
                "unlock" -> unlockWithFinger(call.argument("vault")!!, call.argument("title")!!, finger)
                "forgetFinger" -> {
                    forgetFinger(call.arguments<String>()!!)
                    result.success(null)
                }
                "openAutofillSettings" -> {
                    val launched = openAutofillSettings()
                    result.success(launched)
                }
                else -> result.notImplemented()
            }
        }
    }

    private fun choose(intent: Intent, request: Int, result: MethodChannel.Result) {
        choosing?.success(null)
        choosing = result
        intent.addCategory(Intent.CATEGORY_OPENABLE).type = if (request != CREATE) "*/*" else "application/octet-stream"
        @Suppress("DEPRECATION")
        startActivityForResult(intent, request)
    }

    @Deprecated("FlutterActivity is no ComponentActivity")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != OPEN && requestCode != CREATE && requestCode != IMPORT) return
        val result = choosing ?: return
        choosing = null
        val file = data?.data?.takeIf { resultCode == Activity.RESULT_OK } ?: return result.success(null)
        if (requestCode != OPEN) result.success(file.toString()) else answer(result) { read(file) }
    }

    /** `work` is slow. */
    private fun answer(result: MethodChannel.Result, work: () -> ByteArray?) {
        thread {
            val bytes = runCatching(work).getOrNull()
            runOnUiThread {
                if (bytes != null) result.success(bytes) else result.error("unavailable", null, null)
            }
        }
    }

    private fun writeAndRead(call: MethodCall): ByteArray? {
        val file = Uri.parse(call.argument<String>("file"))
        // `wt`: nothing of a longer file stays behind it.
        contentResolver.openOutputStream(file, "wt")!!.use { it.write(call.argument<ByteArray>("bytes")!!) }
        return read(file)
    }

    private fun copy(result: MethodChannel.Result, secret: () -> String) {
        if (runCatching { copySecret(secret()) }.isSuccess) result.success(null) else result.error("unavailable", null, null)
    }

    private fun read(file: Uri): ByteArray? = contentResolver.openInputStream(file)?.use { input ->
        readBounded(input, MOST_BYTES)
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grants: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grants)
        if (requestCode != CAMERA) return
        val job = asking
        asking = null
        if (job != null && reader === job) {
            if (grants.firstOrNull() == PackageManager.PERMISSION_GRANTED) job.start() else job.finish("Camera")
        }
    }

    override fun onStop() {
        reader?.finish()
        super.onStop()
    }

    private fun openAutofillSettings(): Boolean {
        val data = Uri.parse("package:$packageName")
        val candidates = buildList {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                add(Intent("android.settings.CREDENTIAL_PROVIDER").setData(data))
            }
            add(Intent(Settings.ACTION_REQUEST_SET_AUTOFILL_SERVICE).setData(data))
        }
        return candidates.any { intent ->
            runCatching { startActivity(intent) }.isSuccess
        }
    }
}
