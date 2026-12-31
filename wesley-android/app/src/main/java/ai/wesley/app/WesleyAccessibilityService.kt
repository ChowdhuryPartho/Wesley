package ai.wesley.app

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.content.Intent
import android.graphics.Path
import android.graphics.Rect
import android.net.Uri
import android.os.SystemClock
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo

/**
 * Wesley's hands. Reads the screen through the accessibility tree (fast,
 * structured) and performs taps, scrolls and typing on the user's behalf.
 *
 * Rules enforced here:
 *  - Dry-run: every action is previewed as an on-screen ring, nothing is
 *    performed until the user turns dry-run off.
 *  - Protected apps are never touched: the service stands down entirely.
 */
class WesleyAccessibilityService : AccessibilityService() {

    var currentForegroundPackage: String? = null
        private set

    val overlay: OverlayController by lazy { OverlayController(this) }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        val pkg = event?.packageName?.toString() ?: return
        currentForegroundPackage = pkg
    }

    /** Protected apps are a hard stop, not a setting. */
    private fun blocked(): Boolean =
        CoreBridge.isProtectedApp(currentForegroundPackage ?: return true)

    fun tap(x: Int, y: Int) {
        if (blocked()) return
        if (CoreBridge.dryRun) { overlay.showRing(x, y); return }
        overlay.showRing(x, y)
        val path = Path().apply { moveTo(x.toFloat(), y.toFloat()) }
        val gesture = GestureDescription.Builder()
            .addStroke(GestureDescription.StrokeDescription(path, 0, 60))
            .build()
        dispatchGesture(gesture, null, null)
    }

    fun scroll(dy: Int) {
        if (blocked()) return
        val metrics = resources.displayMetrics
        val cx = metrics.widthPixels / 2f
        val y0 = metrics.heightPixels * (if (dy < 0) 0.75f else 0.25f)
        val y1 = y0 + dy
        if (CoreBridge.dryRun) {
            overlay.showRing(cx.toInt(), y0.toInt(), radius = 60)
            return
        }
        val path = Path().apply {
            moveTo(cx, y0)
            lineTo(cx, y1)
        }
        val gesture = GestureDescription.Builder()
            .addStroke(GestureDescription.StrokeDescription(path, 0, 220))
            .build()
        dispatchGesture(gesture, null, null)
    }

    fun typeText(text: String) {
        if (blocked()) return
        val focus = rootInActiveWindow?.findFocus(AccessibilityNodeInfo.FOCUS_INPUT) ?: return
        if (CoreBridge.dryRun) {
            val r = Rect(); focus.getBoundsInScreen(r)
            overlay.showRing(r.centerX(), r.centerY())
            return
        }
        val args = android.os.Bundle().apply {
            putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text)
        }
        focus.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args)
    }

    fun openApp(packageId: String) {
        if (CoreBridge.isProtectedApp(packageId)) return
        if (CoreBridge.dryRun) {
            overlay.showRing(
                resources.displayMetrics.widthPixels / 2,
                resources.displayMetrics.heightPixels / 2,
                radius = 120,
            )
            return
        }
        val intent = packageManager.getLaunchIntentForPackage(packageId) ?: run {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("market://details?id=$packageId")))
            return
        }
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        startActivity(intent)
    }

    /** Finds the screen position of the first clickable node whose text
     * or content description contains [needle]; used for element-level
     * taps so coordinates come from the live tree, not a stale model. */
    fun locate(needle: String): Pair<Int, Int>? {
        if (blocked()) return null
        val root = rootInActiveWindow ?: return null
        val nodes = root.findAccessibilityNodeInfosByText(needle)
        for (node in nodes) {
            var target: AccessibilityNodeInfo? = node
            while (target != null && !target.isClickable) target = target.parent
            if (target != null) {
                val r = Rect()
                target.getBoundsInScreen(r)
                return r.centerX() to r.centerY()
            }
        }
        return null
    }

    fun stepToNextPost(stepDownPixels: Int = 600) = scroll(-stepDownPixels)

    override fun onInterrupt() {}
    override fun onServiceConnected() { instance = this }
    override fun onDestroy() { instance = null; overlay.remove() }

    companion object {
        @Volatile var instance: WesleyAccessibilityService? = null
    }
}
