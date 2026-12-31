package ai.wesley.app

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.PixelFormat
import android.os.Handler
import android.os.Looper
import android.view.View
import android.view.WindowManager

/**
 * Draws the on-screen feedback that makes actions visible: a ring around
 * the element Wesley is about to act on. In dry-run this ring IS the
 * action; live it is confirmation while the tap happens.
 */
class OverlayController(private val context: Context) {

    private val windowManager =
        context.getSystemService(Context.WINDOW_SERVICE) as WindowManager
    private val main = Handler(Looper.getMainLooper())
    private var overlay: RingView? = null

    fun showRing(x: Int, y: Int, radius: Int = 44, holdMs: Long = 900) {
        main.post {
            remove()
            val view = RingView(context, radius)
            val params = WindowManager.LayoutParams(
                WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
                    or WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE
                    or WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
                PixelFormat.TRANSLUCENT,
            )
            params.x = x - radius
            params.y = y - radius
            params.width = radius * 2
            params.height = radius * 2
            overlay = view
            windowManager.addView(view, params)
            main.postDelayed({ remove() }, holdMs)
        }
    }

    fun remove() {
        overlay?.let {
            try { windowManager.removeView(it) } catch (_: Exception) {}
        }
        overlay = null
    }

    private class RingView(context: Context, radius: Int) : View(context) {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 5f
            color = Color.parseColor("#F59E0B") // Wesley spark amber
        }

        override fun onDraw(canvas: Canvas) {
            val cx = width / 2f
            val cy = height / 2f
            canvas.drawCircle(cx, cy, radius.toFloat() - 8f, paint)
        }
    }
}
