package io.github.modupdf.modupdf_mobile

import android.content.Context
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import android.print.PrintManager
import java.io.File

/** 안드로이드 인쇄 창을 연다. PDF 파일을 그대로 넘긴다. */
fun printPdf(context: Context, file: File) {
    val adapter = object : PrintDocumentAdapter() {
        override fun onLayout(
            old: PrintAttributes?, new: PrintAttributes?, cancel: CancellationSignal?,
            callback: LayoutResultCallback, extras: Bundle?,
        ) {
            val info = PrintDocumentInfo.Builder(file.name).setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT).build()
            callback.onLayoutFinished(info, true)
        }

        override fun onWrite(
            pages: Array<out PageRange>?, destination: ParcelFileDescriptor,
            cancel: CancellationSignal?, callback: WriteResultCallback,
        ) {
            try {
                file.inputStream().use { input ->
                    ParcelFileDescriptor.AutoCloseOutputStream(destination).use { input.copyTo(it) }
                }
                callback.onWriteFinished(arrayOf(PageRange.ALL_PAGES))
            } catch (e: Exception) {
                callback.onWriteFailed(e.message)
            }
        }
    }
    (context.getSystemService(Context.PRINT_SERVICE) as PrintManager).print(file.name, adapter, null)
}
