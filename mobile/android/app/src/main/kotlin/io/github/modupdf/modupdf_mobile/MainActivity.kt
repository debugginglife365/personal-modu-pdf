package io.github.modupdf.modupdf_mobile

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.io.File
import kotlin.concurrent.thread

class MainActivity : FlutterActivity() {
    private var channel: MethodChannel? = null
    private var picking: MethodChannel.Result? = null
    private var launchUri: Uri? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        // 화면이 다시 만들어질 때는 같은 문서를 또 열지 않는다
        if (savedInstanceState == null) launchUri = sharedUri(intent)
        super.onCreate(savedInstanceState)
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        channel = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "modupdf/native").apply {
            setMethodCallHandler { call, result ->
                when (call.method) {
                    "docsDir" -> result.success(File(filesDir, "docs").apply { mkdirs() }.path)
                    "initial" -> launchUri.also { launchUri = null }?.let { import(it, result) } ?: result.success(null)
                    "pick" -> {
                        picking = result
                        startActivityForResult(
                            Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/pdf"), 1,
                        )
                    }
                    "share" -> {
                        val uri = FileProvider.getUriForFile(this@MainActivity, "$packageName.files", File(call.arguments as String))
                        val send = Intent(Intent.ACTION_SEND).setType("application/pdf")
                            .putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                        send.clipData = android.content.ClipData.newRawUri("", uri)
                        startActivity(Intent.createChooser(send, "공유"))
                        result.success(null)
                    }
                    else -> result.notImplemented()
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val uri = sharedUri(intent) ?: return
        import(uri, object : MethodChannel.Result {
            override fun success(result: Any?) { channel?.invokeMethod("opened", result) }
            override fun error(code: String, message: String?, details: Any?) { channel?.invokeMethod("openFailed", message) }
            override fun notImplemented() {}
        })
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != 1) return
        val result = picking ?: return
        picking = null
        val uri = data?.data
        if (resultCode != Activity.RESULT_OK || uri == null) result.success(null) else import(uri, result)
    }

    @Suppress("DEPRECATION")
    private fun sharedUri(intent: Intent?): Uri? = when (intent?.action) {
        Intent.ACTION_VIEW -> intent.data
        Intent.ACTION_SEND -> intent.getParcelableExtra(Intent.EXTRA_STREAM)
        else -> null
    }?.takeIf { it.scheme == "content" }  // 다른 앱이 이 앱의 내부 파일 경로를 넘기지 못하게

    /** 받은 문서를 앱 안으로 복사한다. 같은 이름이면 (2), (3)을 붙인다. */
    private fun import(uri: Uri, result: MethodChannel.Result) {
        thread {
            try {
                val raw = contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                    ?.use { if (it.moveToFirst()) it.getString(0) else null }
                var name = (raw ?: "문서.pdf").substringAfterLast('/').replace(Regex("[\\\\:*?\"<>|\\p{Cc}]"), "_").takeLast(120)
                if (!name.lowercase().endsWith(".pdf")) name += ".pdf"
                val dir = File(filesDir, "docs").apply { mkdirs() }
                val temp = File.createTempFile("recv", ".part", dir)
                contentResolver.openInputStream(uri)!!.use { input -> temp.outputStream().use { input.copyTo(it) } }
                val stem = name.dropLast(4)
                var target = File(dir, name)
                var n = 2
                while (target.exists() && !target.readBytes().contentEquals(temp.readBytes())) target = File(dir, "$stem (${n++}).pdf")
                if (target.exists()) temp.delete() else temp.renameTo(target)
                runOnUiThread { result.success(target.path) }
            } catch (e: Exception) {
                android.util.Log.w("modupdf", "import failed: ${e.javaClass.name}: ${e.message}")
                runOnUiThread { result.error("import", "파일을 읽지 못했습니다", null) }
            }
        }
    }
}
