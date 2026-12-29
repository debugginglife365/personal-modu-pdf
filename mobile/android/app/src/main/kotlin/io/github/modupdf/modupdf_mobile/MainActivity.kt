package io.github.modupdf.modupdf_mobile

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import com.google.mlkit.vision.documentscanner.GmsDocumentScannerOptions
import com.google.mlkit.vision.documentscanner.GmsDocumentScanning
import com.google.mlkit.vision.documentscanner.GmsDocumentScanningResult
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.io.File
import kotlin.concurrent.thread
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class MainActivity : FlutterActivity() {
    private var channel: MethodChannel? = null
    private var picking: MethodChannel.Result? = null
    private var launchUri: Uri? = null
    private var pending: MethodChannel.Result? = null
    private var saving: String? = null
    private val scope = MainScope()

    override fun onCreate(savedInstanceState: Bundle?) {
        // 화면이 다시 만들어질 때는 같은 문서를 또 열지 않는다
        if (savedInstanceState == null) launchUri = sharedUri(intent)
        super.onCreate(savedInstanceState)
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        channel = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "modupdf/native").apply {
            setMethodCallHandler { call, result ->
                // 새 선택 요청이 왔다는 것은 화면이 다시 눌린다는 뜻이다. 남아 있던 앞 요청은 빈 답으로 끝내고 진행한다
                // (막아 두면 한 번의 실패 뒤에 모든 선택 창이 열리지 않는다)
                if (call.method in setOf("saveTo", "pickMany", "pickImage", "scan")) {
                    pending?.success(null)
                    pending = null
                }
                if (call.method == "pick") {
                    picking?.success(null)
                    picking = null
                }
                when (call.method) {
                    "model" -> result.success(android.os.Build.MODEL)
                    "workDir" -> {
                        val dir = File(cacheDir, "out/${System.currentTimeMillis()}").apply { mkdirs() }
                        result.success(dir.path)
                    }
                    "shareMany" -> {
                        val uris = ArrayList((call.arguments as List<*>).map {
                            FileProvider.getUriForFile(this@MainActivity, "$packageName.files", File(it as String))
                        })
                        val send = Intent(Intent.ACTION_SEND_MULTIPLE).setType("*/*")
                            .putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
                            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                        send.clipData = android.content.ClipData.newRawUri("", uris.first()).apply {
                            uris.drop(1).forEach { addItem(android.content.ClipData.Item(it)) }
                        }
                        startActivity(Intent.createChooser(send, "공유"))
                        result.success(null)
                    }
                    // 다운로드/ModuPDF 에 복사(안드로이드 10 이상은 권한이 필요 없다)
                    "saveDownloads" -> {
                        val paths = (call.arguments as List<*>).map { it as String }
                        thread {
                            var saved = 0
                            val done = runCatching {
                                for (path in paths) {
                                    val values = android.content.ContentValues().apply {
                                        put(android.provider.MediaStore.Downloads.DISPLAY_NAME, File(path).name)
                                        put(android.provider.MediaStore.Downloads.RELATIVE_PATH, "Download/ModuPDF")
                                    }
                                    val target = contentResolver.insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)!!
                                    try {
                                        contentResolver.openOutputStream(target)!!.use { out -> File(path).inputStream().use { it.copyTo(out) } }
                                    } catch (e: Exception) {
                                        contentResolver.delete(target, null, null)
                                        throw e
                                    }
                                    saved++
                                }
                            }
                            val message = if (saved > 0) "${paths.size}개 중 ${saved}개만 저장했습니다" else "저장하지 못했습니다"
                            runOnUiThread { done.fold({ result.success(true) }, { result.error("save", message, null) }) }
                        }
                    }
                    "print" -> {
                        printPdf(this@MainActivity, File(call.arguments as String))
                        result.success(null)
                    }
                    "libDir" -> result.success(applicationInfo.nativeLibraryDir)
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
                    // 사용자가 고른 곳(다운로드 등)에 복사
                    "saveTo" -> {
                        pending = result
                        saving = call.arguments as String
                        startActivityForResult(
                            Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                                .setType("application/pdf").putExtra(Intent.EXTRA_TITLE, File(saving!!).name), 2,
                        )
                    }
                    // 합치기용: PDF와 사진 여러 개를 골라 앱 안으로 복사한 경로 목록
                    "pickMany" -> {
                        pending = result
                        startActivityForResult(
                            Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
                                .putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("application/pdf", "image/*"))
                                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true), 3,
                        )
                    }
                    // 도장·서명 그림: 고른 사진의 바이트
                    "pickImage" -> {
                        pending = result
                        startActivityForResult(
                            Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("image/*"), 4,
                        )
                    }
                    // 서명 보관: Android Keystore 키로 암호화·복호화
                    "seal" -> result.success(Vault.seal(call.arguments as ByteArray))
                    "unseal" -> result.success(runCatching { Vault.unseal(call.arguments as ByteArray) }.getOrNull())
                    "ocr" -> {
                        val bytes = call.arguments as ByteArray
                        scope.launch {
                            try {
                                result.success(withContext(Dispatchers.Default) { Ocr.read(applicationContext, bytes) })
                            } catch (e: Throwable) {
                                android.util.Log.w("modupdf", "ocr failed: ${e.javaClass.name}")
                                result.error("ocr", "글자를 인식하지 못했습니다", null)
                            }
                        }
                    }
                    // 카메라 문서 스캔(Google Play 서비스). 결과 PDF 를 앱 안으로 복사한다
                    "scan" -> {
                        val options = GmsDocumentScannerOptions.Builder()
                            .setGalleryImportAllowed(true)
                            .setResultFormats(GmsDocumentScannerOptions.RESULT_FORMAT_PDF)
                            .setScannerMode(GmsDocumentScannerOptions.SCANNER_MODE_FULL)
                            .build()
                        fun failed(e: Throwable) {
                            android.util.Log.w("modupdf", "scan failed: ${e.javaClass.name}")
                            pending = null
                            result.error("scan", "이 휴대폰에서는 스캔을 열 수 없습니다", null)
                        }
                        try {
                            GmsDocumentScanning.getClient(options).getStartScanIntent(this@MainActivity)
                                .addOnSuccessListener {
                                    try {
                                        startIntentSenderForResult(it, 5, null, 0, 0, 0)
                                    } catch (e: Exception) {
                                        failed(e)
                                    }
                                }
                                .addOnFailureListener { failed(it) }
                            pending = result
                        } catch (e: Exception) {
                            failed(e)
                        }
                    }
                    "shareText" -> {
                        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, call.arguments as String)
                        startActivity(Intent.createChooser(send, "보내기"))
                        result.success(null)
                    }
                    "version" -> result.success(packageManager.getPackageInfo(packageName, 0).versionName)
                    "updatesDir" -> result.success(File(cacheDir, "updates").apply { mkdirs() }.path)
                    "install" -> {
                        val uri = FileProvider.getUriForFile(this@MainActivity, "$packageName.files", File(call.arguments as String))
                        startActivity(
                            Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive")
                                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK),
                        )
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
        if (requestCode == 5) {
            val result = pending ?: return
            pending = null
            val pdf = GmsDocumentScanningResult.fromActivityResultIntent(data)?.pdf?.uri
            if (resultCode != Activity.RESULT_OK || pdf == null) return result.success(null)
            thread {
                val value = runCatching {
                    val dir = File(filesDir, "docs").apply { mkdirs() }
                    val stamp = java.text.SimpleDateFormat("yyyyMMdd_HHmmss", java.util.Locale.ROOT).format(java.util.Date())
                    val target = File(dir, "스캔_$stamp.pdf")
                    contentResolver.openInputStream(pdf)!!.use { input -> target.outputStream().use { input.copyTo(it) } }
                    target.path
                }
                runOnUiThread { value.fold({ result.success(it) }, { result.error("scan", "스캔 결과를 읽지 못했습니다", null) }) }
            }
            return
        }
        if (requestCode in 2..4) {
            val result = pending ?: return
            pending = null
            val ok = resultCode == Activity.RESULT_OK
            val uris = if (!ok) emptyList() else data?.clipData?.let { c -> (0 until c.itemCount).map { c.getItemAt(it).uri } }
                ?: listOfNotNull(data?.data)
            thread {
                val value = runCatching<Any?> {
                    when (requestCode) {
                        2 -> uris.firstOrNull()?.let { target ->
                            try {
                                contentResolver.openOutputStream(target, "wt")!!.use { out -> File(saving!!).inputStream().use { it.copyTo(out) } }
                            } catch (e: Exception) {
                                // 반쯤 쓴 파일을 남기지 않는다
                                runCatching { android.provider.DocumentsContract.deleteDocument(contentResolver, target) }
                                throw e
                            }
                            true
                        } ?: false
                        3 -> uris.map { copyIn(it) }
                        else -> uris.firstOrNull()?.let { contentResolver.openInputStream(it)!!.use { s -> s.readBytes() } }
                    }
                }
                runOnUiThread {
                    value.fold({ result.success(it) }, { result.error("file", "파일을 처리하지 못했습니다", null) })
                }
            }
            return
        }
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

    /** 받은 파일을 앱 안으로 복사한다. 같은 이름의 다른 파일이 있으면 (2), (3)을 붙인다. */
    private fun copyIn(uri: Uri): String {
        val raw = contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null }
        var name = (raw ?: "문서.pdf").substringAfterLast('/').replace(Regex("[\\\\:*?\"<>|\\p{Cc}]"), "_").takeLast(120)
        val type = contentResolver.getType(uri).orEmpty()
        val image = type.startsWith("image/")
        if (!image && !name.lowercase().endsWith(".pdf")) name += ".pdf"
        val dir = File(if (image) cacheDir else filesDir, "docs").apply { mkdirs() }
        val temp = File.createTempFile("recv", ".part", dir)
        contentResolver.openInputStream(uri)!!.use { input -> temp.outputStream().use { input.copyTo(it) } }
        val dot = name.lastIndexOf('.').takeIf { it > 0 } ?: name.length
        val stem = name.substring(0, dot)
        val ext = name.substring(dot)
        var target = File(dir, name)
        var n = 2
        while (target.exists() && !sameContent(target, temp)) target = File(dir, "$stem (${n++})$ext")
        if (target.exists()) temp.delete() else temp.renameTo(target)
        if (!image) return target.path
        val jpeg = File(dir, "${target.nameWithoutExtension}.jpg")
        val converted = File.createTempFile("conv", ".jpg", dir)
        toJpeg(target, converted)
        target.delete()
        converted.renameTo(jpeg)
        return jpeg.path
    }

    private fun import(uri: Uri, result: MethodChannel.Result) {
        thread {
            try {
                val path = copyIn(uri)
                runOnUiThread { result.success(path) }
            } catch (e: Exception) {
                android.util.Log.w("modupdf", "import failed: ${e.javaClass.name}")
                runOnUiThread { result.error("import", "파일을 읽지 못했습니다", null) }
            }
        }
    }
}

/** 큰 파일도 통째로 메모리에 올리지 않고 비교한다. */
private fun sameContent(a: File, b: File): Boolean {
    if (a.length() != b.length()) return false
    a.inputStream().buffered().use { x ->
        b.inputStream().buffered().use { y ->
            val left = ByteArray(65536)
            val right = ByteArray(65536)
            while (true) {
                val n = x.readNBytes(left, 0, left.size)
                y.readNBytes(right, 0, right.size)
                if (n == 0) return true
                if (!left.contentEquals(right)) return false
            }
        }
    }
}
