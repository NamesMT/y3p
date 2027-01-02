package app.y3p

import android.app.Activity
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.pdf.PdfDocument
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import android.print.PrintManager
import android.print.pdf.PrintedPdfDocument
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import java.io.FileOutputStream

/** One page with the code of a recovery kit, in words and as a QR code. */
class Kit(val title: String, val texts: List<String>, val code: String, val squares: ByteArray, val size: Int)

fun Activity.printKit(kit: Kit) {
    val paper = PrintAttributes.Builder().setColorMode(PrintAttributes.COLOR_MODE_MONOCHROME).build()
    getSystemService(PrintManager::class.java).print(kit.title, Adapter(this, kit), paper)
}

/** In points, of which an inch has 72 */
private const val EDGE = 54f
private const val QR = 150f
private const val QR_BORDER = 4

private class Adapter(private val activity: Activity, private val kit: Kit) : PrintDocumentAdapter() {
    private lateinit var paper: PrintAttributes

    override fun onLayout(
        old: PrintAttributes?, new: PrintAttributes, cancelled: CancellationSignal, done: LayoutResultCallback, extras: Bundle?,
    ) {
        paper = new
        val info = PrintDocumentInfo.Builder("${kit.title}.pdf")
            .setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT).setPageCount(1).build()
        done.onLayoutFinished(info, old != new)
    }

    override fun onWrite(
        pages: Array<PageRange>, to: ParcelFileDescriptor, cancelled: CancellationSignal, done: WriteResultCallback,
    ) {
        val document: PdfDocument = PrintedPdfDocument(activity, paper)
        val written = runCatching {
            val page = (document as PrintedPdfDocument).startPage(0)
            draw(page.canvas)
            document.finishPage(page)
            FileOutputStream(to.fileDescriptor).use(document::writeTo)
        }
        document.close()
        if (written.isSuccess) done.onWriteFinished(arrayOf(PageRange.ALL_PAGES)) else done.onWriteFailed(null)
    }

    private fun draw(canvas: Canvas) {
        val width = (canvas.width - 2 * EDGE).toInt()
        canvas.translate(EDGE, EDGE)

        fun write(text: String, size: Float, face: Typeface, after: Float) {
            val ink = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
                textSize = size
                typeface = face
                color = Color.BLACK
            }
            val block = StaticLayout.Builder.obtain(text, 0, text.length, ink, width)
                .setAlignment(Layout.Alignment.ALIGN_NORMAL).setLineSpacing(0f, 1.2f).build()
            block.draw(canvas)
            canvas.translate(0f, block.height + after)
        }

        write(kit.title, 20f, Typeface.DEFAULT_BOLD, 10f)
        write(kit.texts.first(), 11f, Typeface.DEFAULT, 18f)
        // 3 groups in a row, so that they can be counted.
        val rows = kit.code.split('-').chunked(3).joinToString("\n") { it.joinToString("   ") }
        write(rows, 22f, Typeface.MONOSPACE, 18f)
        square(canvas)
        canvas.translate(0f, QR + 18f)
        kit.texts.drop(1).forEach { write(it, 11f, Typeface.DEFAULT, 8f) }
    }

    private fun square(canvas: Canvas) {
        val side = QR / (kit.size + 2 * QR_BORDER)
        val ink = Paint().apply { color = Color.BLACK }
        kit.squares.forEachIndexed { index, dark ->
            if (dark.toInt() == 0) return@forEachIndexed
            val x = (index % kit.size + QR_BORDER) * side
            val y = (index / kit.size + QR_BORDER) * side
            canvas.drawRect(x, y, x + side, y + side, ink)
        }
    }
}
