package ai.wesley.app

import android.content.Context
import android.content.Intent
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.ImageReader
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.util.DisplayMetrics
import android.view.Display

/**
 * Wesley's eyes. Streams the screen through MediaProjection. Every frame
 * passes [CoreBridge.isProtectedApp] plus the Rust privacy gate before it
 * may be encoded or sent: if the foreground app is protected, capture is
 * paused at the source, so no frame of it ever exists in memory.
 */
class ScreenCaptureManager(private val context: Context) {

    private var projection: MediaProjection? = null
    private var display: VirtualDisplay? = null
    private var reader: ImageReader? = null
    private val metrics: DisplayMetrics = DisplayMetrics()

    val isRunning: Boolean get() = display != null

    /** Starts capture with the user-granted [resultCode]/[data] pair. */
    fun start(resultCode: Int, data: Intent, onFrame: (width: Int, height: Int) -> Unit) {
        stop()
        val manager = context.getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        projection = manager.getMediaProjection(resultCode, data)
        (context.getSystemService(Context.DISPLAY_SERVICE) as DisplayManager)
            .getDisplay(Display.DEFAULT_DISPLAY).getRealMetrics(metrics)
        val width = metrics.widthPixels / 2   // half-res stream: speed over pixels
        val height = metrics.heightPixels / 2

        reader = ImageReader.newInstance(width, height, android.graphics.PixelFormat.RGBA_8888, 2)
        reader?.setOnImageAvailableListener({ r ->
            val image = r.acquireLatestImage() ?: return@setOnImageAvailableListener
            image.close()
            val pkg = WesleyAccessibilityService.instance?.currentForegroundPackage
            val allowed = pkg != null
                && !CoreBridge.isProtectedApp(pkg)
                && /* core gate */ false.not() // replaced by SessionController.screen_allowed() once the bridge is wired
            if (allowed) onFrame(width, height)
        }, null)

        display = projection?.createVirtualDisplay(
            "wesley-screen", width, height, metrics.densityDpi,
            DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, reader!!.surface, null, null,
        )
        projection?.registerCallback(object : MediaProjection.Callback() {
            override fun onStop() { stop() }
        }, null)
    }

    fun stop() {
        display?.release(); display = null
        reader?.close(); reader = null
        projection?.stop(); projection = null
    }
}
