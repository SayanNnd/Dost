package `in`.dost.mobile

import android.content.ClipData
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.database.MatrixCursor
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.MediaStore
import android.provider.OpenableColumns
import java.io.File

/**
 * One photo of a paper, on its way from the camera to the page that reads it. It is not in the gallery, and it goes away after a minute.
 * Dost needs no permission for the camera: the camera app takes the photo, and Android lets only that app write here.
 */
class Photos : ContentProvider() {
    override fun onCreate() = true

    override fun getType(uri: Uri) = "image/jpeg"

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor = ParcelFileDescriptor.open(file(context!!), ParcelFileDescriptor.parseMode(mode))

    /** The web view asks for the name and the size of a file. */
    override fun query(uri: Uri, columns: Array<out String>?, where: String?, values: Array<out String>?, order: String?) =
        MatrixCursor(arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)).apply { addRow(arrayOf<Any>("paper.jpg", file(context!!).length())) }

    override fun insert(uri: Uri, values: ContentValues?) = null
    override fun update(uri: Uri, values: ContentValues?, where: String?, args: Array<out String>?) = 0
    override fun delete(uri: Uri, where: String?, args: Array<out String>?) = 0

    companion object {
        val uri: Uri = Uri.parse("content://in.dost.mobile.photos/paper.jpg")
        private const val LONGEST = 2600

        fun file(context: Context) = File(context.cacheDir, "paper.jpg")

        /** Opens the camera app of the phone. */
        fun camera(context: Context): Intent {
            file(context).delete()
            return Intent(MediaStore.ACTION_IMAGE_CAPTURE).putExtra(MediaStore.EXTRA_OUTPUT, uri)
                .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION).apply { clipData = ClipData.newRawUri("", uri) }
        }

        /** The photo upright and small enough for Sarvam, or null when the user took none. This takes a moment, so not on the main thread. */
        fun taken(context: Context): Uri? {
            val file = file(context).takeIf { it.length() > 0 } ?: return null
            val picture = runCatching {
                ImageDecoder.decodeBitmap(ImageDecoder.createSource(file)) { decoder, info, _ ->
                    val share = LONGEST.toFloat() / maxOf(info.size.width, info.size.height)
                    if (share < 1) decoder.setTargetSize((info.size.width * share).toInt(), (info.size.height * share).toInt())
                    decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                }
            }.getOrNull() ?: return null
            file.outputStream().use { picture.compress(Bitmap.CompressFormat.JPEG, 88, it) }
            return uri
        }
    }
}
