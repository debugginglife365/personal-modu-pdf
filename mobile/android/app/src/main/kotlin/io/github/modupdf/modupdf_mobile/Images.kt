package io.github.modupdf.modupdf_mobile

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import androidx.exifinterface.media.ExifInterface
import java.io.File

/** 받은 사진을 방향대로 세우고 긴 변 3000px 이하의 JPEG 로 바꾼다. */
fun toJpeg(source: File, target: File) {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(source.path, bounds)
    var sample = 1
    while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= 3000) sample *= 2
    val bitmap = BitmapFactory.decodeFile(source.path, BitmapFactory.Options().apply { inSampleSize = sample })
        ?: error("사진을 읽지 못했습니다")
    val scale = minOf(1f, 3000f / maxOf(bitmap.width, bitmap.height))
    val matrix = Matrix().apply {
        postScale(scale, scale)
        postRotate(ExifInterface(source.path).rotationDegrees.toFloat())
    }
    val turned = Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, matrix, true)
    // 투명한 부분은 흰색으로
    val flat = Bitmap.createBitmap(turned.width, turned.height, Bitmap.Config.ARGB_8888)
    Canvas(flat).apply { drawColor(Color.WHITE); drawBitmap(turned, 0f, 0f, null) }
    target.outputStream().use { flat.compress(Bitmap.CompressFormat.JPEG, 90, it) }
}
