package io.github.modupdf.modupdf_mobile

import android.content.Context
import android.graphics.BitmapFactory
import com.paddle.ocr.EngineConfig
import com.paddle.ocr.PaddleOCR
import com.paddle.ocr.PaddleOCRConfig

/** 휴대전화 안 글자 인식(PP-OCRv5 한글). 사진과 글자는 밖으로 나가지 않는다. */
object Ocr {
    private var engine: PaddleOCR? = null

    /** 줄마다 [글자, x, y, w, h] (그림 기준 0~1) */
    suspend fun read(context: Context, image: ByteArray): List<List<Any>> {
        System.loadLibrary("opencv_java4")
        val dir = "flutter_assets/assets/ocr"
        val ocr = engine ?: PaddleOCR.create(
            context,
            // 긴 변을 제한해 메모리를 아낀다
            PaddleOCRConfig(detLimitSideLen = 1600, detLimitType = "max"),
            EngineConfig(),
            "$dir/det.onnx", "$dir/rec.onnx", "$dir/rec.yml",
        ).also { engine = it }
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(image, 0, image.size, size)
        val w = size.outWidth.toDouble()
        val h = size.outHeight.toDouble()
        return ocr.recognize(image).results.filter { it.text.isNotBlank() }.map { r ->
            val left = r.box.points.minOf { it.x }
            val right = r.box.points.maxOf { it.x }
            val top = r.box.points.minOf { it.y }
            val bottom = r.box.points.maxOf { it.y }
            listOf(r.text, left / w, top / h, (right - left) / w, (bottom - top) / h)
        }
    }
}
