package dev.rune.paperless_ai

import android.content.ClipData
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import java.io.File
import java.io.FileNotFoundException
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID

/**
 * Private [ContentProvider] backed exclusively by `context.cacheDir/ephemeral-camera/`.
 *
 * Files written here by the Android camera app are invisible to Android MediaStore / Gallery /
 * Photos apps and are wiped immediately once Rust reads the bytes into RAM.
 */
class CameraCaptureProvider : ContentProvider() {

    override fun onCreate(): Boolean = true

    override fun getType(uri: Uri): String = "image/jpeg"

    override fun query(
        uri: Uri,
        projection: Array<out String>?,
        selection: String?,
        selectionArgs: Array<out String>?,
        sortOrder: String?,
    ): Cursor? {
        val file = resolveFile(uri) ?: return null
        val cols = projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        val cursor = MatrixCursor(cols, 1)
        val row = arrayOfNulls<Any>(cols.size)
        for (i in cols.indices) {
            row[i] = when (cols[i]) {
                OpenableColumns.DISPLAY_NAME -> file.name
                OpenableColumns.SIZE -> if (file.exists()) file.length() else 0L
                else -> null
            }
        }
        cursor.addRow(row)
        return cursor
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        val file = resolveFile(uri) ?: throw FileNotFoundException("Invalid camera URI: $uri")
        file.parentFile?.mkdirs()
        val pfdMode = parseMode(mode)
        if ((pfdMode and ParcelFileDescriptor.MODE_WRITE_ONLY) != 0 ||
            (pfdMode and ParcelFileDescriptor.MODE_READ_WRITE) != 0
        ) {
            if (!file.exists()) {
                file.createNewFile()
            }
        } else if (!file.exists()) {
            throw FileNotFoundException("Camera capture file missing: ${file.name}")
        }
        return ParcelFileDescriptor.open(file, pfdMode)
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int = 0
    override fun update(
        uri: Uri,
        values: ContentValues?,
        selection: String?,
        selectionArgs: Array<out String>?,
    ): Int = 0

    private fun resolveFile(uri: Uri): File? {
        val ctx = context ?: return null
        val name = uri.lastPathSegment ?: return null
        if (!SAFE_NAME.matches(name) || name.contains("..")) return null
        val dir = cacheDir(ctx)
        val target = File(dir, name)
        return if (target.parentFile?.canonicalPath == dir.canonicalPath) target else null
    }

    companion object {
        const val AUTHORITY = "dev.rune.paperless_ai.camera"
        private const val SUBDIR = "ephemeral-camera"
        private val SAFE_NAME = Regex("^[A-Za-z0-9._-]+$")

        fun cacheDir(context: Context): File {
            val dir = File(context.cacheDir, SUBDIR)
            if (!dir.exists()) {
                dir.mkdirs()
            }
            // Extra guard: `.nomedia` prevents any media scanner from ever indexing this directory.
            val nomedia = File(dir, ".nomedia")
            if (!nomedia.exists()) {
                runCatching { nomedia.createNewFile() }
            }
            return dir
        }

        fun createCaptureSlot(context: Context, pageIndex: Int): Pair<File, Uri> {
            val stamp = SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(Date())
            val shortId = UUID.randomUUID().toString().substring(0, 6)
            val filename = "Kamera_${stamp}_Seite_${pageIndex}_${shortId}.jpg"
            val file = File(cacheDir(context), filename)
            val uri = Uri.Builder()
                .scheme("content")
                .authority(AUTHORITY)
                .appendPath(filename)
                .build()
            return Pair(file, uri)
        }

        fun buildClipData(uris: List<Uri>): ClipData? {
            if (uris.isEmpty()) return null
            val clip = ClipData.newRawUri("camera-scans", uris[0])
            for (i in 1 until uris.size) {
                clip.addItem(ClipData.Item(uris[i]))
            }
            return clip
        }

        fun wipeAll(context: Context) {
            val dir = File(context.cacheDir, SUBDIR)
            if (!dir.isDirectory) return
            dir.listFiles()?.forEach { child ->
                if (child.name != ".nomedia") {
                    runCatching { child.delete() }
                }
            }
        }

        private fun parseMode(mode: String): Int = when (mode.lowercase(Locale.US)) {
            "r" -> ParcelFileDescriptor.MODE_READ_ONLY
            "w" -> ParcelFileDescriptor.MODE_WRITE_ONLY or ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_TRUNCATE
            "wt" -> ParcelFileDescriptor.MODE_WRITE_ONLY or ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_TRUNCATE
            "wa" -> ParcelFileDescriptor.MODE_WRITE_ONLY or ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_APPEND
            "rw" -> ParcelFileDescriptor.MODE_READ_WRITE or ParcelFileDescriptor.MODE_CREATE
            "rwt" -> ParcelFileDescriptor.MODE_READ_WRITE or ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_TRUNCATE
            else -> ParcelFileDescriptor.MODE_READ_ONLY
        }
    }
}
