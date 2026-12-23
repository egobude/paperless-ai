package dev.rune.paperless_ai

import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.MediaStore
import android.widget.Toast
import dev.rune.RuneActivity
import java.io.File

/**
 * Custom [RuneActivity] host adding multi-page ephemeral camera capture that never saves photos
 * to the Android Gallery / DCIM / MediaStore.
 *
 * Triggered from Rust without any unsafe JNI via:
 * - `tx.open_url("https://paperless-camera.local/capture")` -> starts camera capture session
 * - `tx.open_url("https://paperless-camera.local/cleanup")` -> deletes all temporary cache scans
 */
class PaperlessActivity : RuneActivity() {

    private val capturedUris = ArrayList<Uri>()
    private var pendingCapturePath: String? = null
    private var pendingCaptureUri: Uri? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (savedInstanceState == null) {
            // Sweep any stale ephemeral files from a previously force-killed session.
            CameraCaptureProvider.wipeAll(this)
        } else {
            pendingCapturePath = savedInstanceState.getString(STATE_PENDING_PATH)
            val savedPendingUri = savedInstanceState.getString(STATE_PENDING_URI)
            pendingCaptureUri = savedPendingUri?.let(Uri::parse)
            val savedList = savedInstanceState.getStringArrayList(STATE_CAPTURED_URIS)
            if (savedList != null) {
                capturedUris.clear()
                savedList.forEach { capturedUris.add(Uri.parse(it)) }
            }
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString(STATE_PENDING_PATH, pendingCapturePath)
        outState.putString(STATE_PENDING_URI, pendingCaptureUri?.toString())
        val list = ArrayList<String>(capturedUris.size)
        capturedUris.forEach { list.add(it.toString()) }
        outState.putStringArrayList(STATE_CAPTURED_URIS, list)
    }

    override fun onDestroy() {
        if (isFinishing) {
            CameraCaptureProvider.wipeAll(this)
        }
        super.onDestroy()
    }

    override fun startActivity(intent: Intent) {
        if (handleInternalCameraBridge(intent)) return
        super.startActivity(intent)
    }

    override fun startActivity(intent: Intent, options: Bundle?) {
        if (handleInternalCameraBridge(intent)) return
        super.startActivity(intent, options)
    }

    private fun handleInternalCameraBridge(intent: Intent?): Boolean {
        if (intent == null || intent.action != Intent.ACTION_VIEW) return false
        val uri = intent.data ?: return false
        if (!CAMERA_BRIDGE_HOST.equals(uri.host, ignoreCase = true)) return false

        when (uri.path) {
            "/capture" -> runOnUiThread { startFreshCameraSession() }
            "/cleanup" -> CameraCaptureProvider.wipeAll(this)
            else -> return false
        }
        return true
    }

    private fun startFreshCameraSession() {
        capturedUris.clear()
        CameraCaptureProvider.wipeAll(this)
        launchCameraShot()
    }

    @Suppress("DEPRECATION")
    private fun launchCameraShot() {
        val pageNumber = capturedUris.size + 1
        val (file, contentUri) = CameraCaptureProvider.createCaptureSlot(this, pageNumber)
        pendingCapturePath = file.absolutePath
        pendingCaptureUri = contentUri

        val captureIntent = Intent(MediaStore.ACTION_IMAGE_CAPTURE).apply {
            putExtra(MediaStore.EXTRA_OUTPUT, contentUri)
            clipData = CameraCaptureProvider.buildClipData(listOf(contentUri))
            addFlags(
                Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION,
            )
        }

        try {
            startActivityForResult(captureIntent, REQUEST_CODE_EPHEMERAL_CAMERA)
        } catch (_: ActivityNotFoundException) {
            runCatching { file.delete() }
            pendingCapturePath = null
            pendingCaptureUri = null
            Toast.makeText(
                this,
                "Keine Kamera-App auf diesem Gerät gefunden.",
                Toast.LENGTH_LONG,
            ).show()
        }
    }

    @Suppress("DEPRECATION")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (requestCode == REQUEST_CODE_EPHEMERAL_CAMERA) {
            val filePath = pendingCapturePath
            val uri = pendingCaptureUri
            pendingCapturePath = null
            pendingCaptureUri = null

            val file = filePath?.let(::File)
            val capturedOk = resultCode == RESULT_OK && file != null && file.exists() && file.length() > 0L

            if (capturedOk && uri != null) {
                capturedUris.add(uri)
                showNextPagePrompt()
            } else {
                // Remove empty/unused temp file immediately.
                if (file != null) {
                    runCatching { file.delete() }
                }
                if (capturedUris.isNotEmpty()) {
                    showNextPagePrompt()
                }
            }
            return
        }
        super.onActivityResult(requestCode, resultCode, data)
    }

    private fun showNextPagePrompt() {
        val count = capturedUris.size
        val title = if (count == 1) {
            "1 Seite aufgenommen"
        } else {
            "$count Seiten aufgenommen"
        }
        val finishLabel = if (count == 1) {
            "Fertig (1 senden)"
        } else {
            "Fertig ($count senden)"
        }

        AlertDialog.Builder(this)
            .setTitle(title)
            .setMessage(
                "Die Bilder werden nicht in der Galerie gespeichert und nach dem Einlesen sofort wieder gelöscht.",
            )
            .setCancelable(false)
            .setPositiveButton("Weitere Seite (+)") { _, _ ->
                launchCameraShot()
            }
            .setNeutralButton(finishLabel) { _, _ ->
                deliverCapturedPhotosToRune()
            }
            .setNegativeButton("Verwerfen") { _, _ ->
                capturedUris.clear()
                CameraCaptureProvider.wipeAll(this)
            }
            .show()
    }

    private fun deliverCapturedPhotosToRune() {
        if (capturedUris.isEmpty()) return
        val urisToSend = ArrayList(capturedUris)
        capturedUris.clear()

        val shareIntent = Intent(Intent.ACTION_SEND_MULTIPLE).apply {
            type = "image/jpeg"
            putExtra(Intent.EXTRA_SUBJECT, CAMERA_EPHEMERAL_SUBJECT)
            putParcelableArrayListExtra(Intent.EXTRA_STREAM, urisToSend)
            clipData = CameraCaptureProvider.buildClipData(urisToSend)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }

        val accepted = dispatchShareIntent(shareIntent)
        if (!accepted) {
            CameraCaptureProvider.wipeAll(this)
        }
    }

    companion object {
        private const val CAMERA_BRIDGE_HOST = "paperless-camera.local"
        private const val CAMERA_EPHEMERAL_SUBJECT = "__paperless_camera_ephemeral__"
        private const val REQUEST_CODE_EPHEMERAL_CAMERA = 0x5041 // "PA"
        private const val STATE_PENDING_PATH = "paperless.camera.pending_path"
        private const val STATE_PENDING_URI = "paperless.camera.pending_uri"
        private const val STATE_CAPTURED_URIS = "paperless.camera.captured_uris"
    }
}
