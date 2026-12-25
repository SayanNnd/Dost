package `in`.dost.mobile

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.Rect
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Base64
import android.view.Display
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.view.WindowManager.LayoutParams
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction
import java.io.ByteArrayOutputStream
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import org.json.JSONArray
import org.json.JSONObject

/**
 * Reads and uses the app in front through the interface of screen readers, and owns the panel over other apps.
 * It looks at the screen only when the engine asks. The commands run on the thread of Hands, the panel on the main thread.
 */
class HandsService : AccessibilityService() {
    private val main = Handler(Looper.getMainLooper())
    private val windows by lazy { getSystemService(WindowManager::class.java) }

    /** The numbers of the items. The same item keeps its number, so the model can use an older view. */
    private val numbers = HashMap<AccessibilityNodeInfo, Int>()
    private val nodes = HashMap<Int, AccessibilityNodeInfo>()
    private var last = 0

    private var panel: DostView? = null
    private val watch: () -> Unit = ::showOrHide

    override fun onServiceConnected() {
        now = this
        Dost.watchers += watch
        Dost.changed()
    }

    override fun onDestroy() {
        now = null
        Dost.watchers -= watch
        panel?.let { windows.removeView(it) }
        panel = null
        Dost.changed()
        super.onDestroy()
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent) = Unit // Dost does not follow what the user does.
    override fun onInterrupt() = Unit

    // ------------------------------------------------------------ reading

    private fun front(): AccessibilityNodeInfo {
        val root = rootInActiveWindow ?: throw Hands.Refused("No app is in front, or it hides its screen.")
        if (root.packageName == packageName) throw Hands.Refused("Dost itself is in front. Open the app that the user means.")
        return root
    }

    fun screen() = describe(front(), null)

    fun node(number: Int) = find(number).let { describe(it, it) }

    private fun find(number: Int): AccessibilityNodeInfo {
        val node = nodes[number]
        if (node == null || !node.refresh() || !node.isVisibleToUser) throw Hands.Refused("There is no item [$number] now. Read the screen again.")
        return node
    }

    private fun number(node: AccessibilityNodeInfo): Int {
        if (numbers.size > 4000) {
            numbers.clear()
            nodes.clear()
        }
        val number = numbers.getOrPut(node) { ++last }
        nodes[number] = node
        return number
    }

    private fun describe(start: AccessibilityNodeInfo, only: AccessibilityNodeInfo?): JSONObject {
        val items = JSONArray()
        fun visit(node: AccessibilityNodeInfo, parent: Int, depth: Int) {
            if (!node.isVisibleToUser || items.length() >= 1500 || depth > 80) return
            val place = items.length()
            items.put(item(node, parent))
            for (i in 0 until node.childCount) node.getChild(i)?.let { visit(it, place, depth + 1) }
        }
        visit(start, -1, 0)
        val app = start.packageName?.toString().orEmpty()
        val name = runCatching { packageManager.getApplicationLabel(packageManager.getApplicationInfo(app, 0)).toString() }.getOrDefault(app)
        val title = getWindows().firstOrNull { it.id == start.windowId }?.title?.toString().orEmpty()
        return JSONObject().put("app", name).put("package", app).put("title", title).put("items", items)
    }

    private fun item(node: AccessibilityNodeInfo, parent: Int) = JSONObject().apply {
        fun text(key: String, value: CharSequence?) {
            if (!value.isNullOrEmpty()) put(key, value.toString())
        }
        fun flag(key: String, value: Boolean) {
            if (value) put(key, true)
        }
        put("ref", number(node))
        if (parent >= 0) put("parent", parent)
        text("class", node.className)
        // What is in a password field does not leave this function.
        if (!node.isPassword && !node.isShowingHintText) text("text", node.text)
        text("description", node.contentDescription)
        text("hint", node.hintText)
        text("label", node.labeledBy?.text)
        text("id", node.viewIdResourceName)
        text("role", node.extras.getCharSequence("AccessibilityNodeInfo.chromeRole"))
        text("url", node.extras.getCharSequence("AccessibilityNodeInfo.targetUrl"))
        flag("password", node.isPassword)
        flag("editable", node.isEditable)
        flag("clickable", node.isClickable)
        flag("checkable", node.isCheckable)
        @Suppress("DEPRECATION") flag("checked", node.isChecked)
        flag("selected", node.isSelected)
        flag("disabled", !node.isEnabled)
    }

    // ------------------------------------------------------------ using

    fun click(number: Int): String {
        val node = find(number)
        if (!node.isEnabled) throw Hands.Refused("This item is disabled.")
        val area = Rect().also(node::getBoundsInScreen)
        ring(area)
        val target = generateSequence(node) { it.parent }.firstOrNull { it.isClickable }
        if (target?.performAction(AccessibilityNodeInfo.ACTION_CLICK) == true) return "Done."
        // Some apps accept only a real touch.
        val touch = Path().apply { moveTo(area.exactCenterX(), area.exactCenterY()) }
        val done = CompletableFuture<Boolean>()
        val answer = object : GestureResultCallback() {
            override fun onCompleted(gesture: GestureDescription?) { done.complete(true) }
            override fun onCancelled(gesture: GestureDescription?) { done.complete(false) }
        }
        hidePanelFor {
            dispatchGesture(GestureDescription.Builder().addStroke(GestureDescription.StrokeDescription(touch, 0, 60)).build(), answer, main)
            if (!runCatching { done.get(2, TimeUnit.SECONDS) }.getOrDefault(false)) throw Hands.Refused("The app did not accept the tap.")
        }
        return "Done."
    }

    fun type(number: Int, text: String, replace: Boolean): String {
        val node = find(number)
        // The engine checks this too, with more rules.
        if (node.isPassword) throw Hands.Refused("This is a password field. Dost never fills these. Ask the user to type it.")
        ring(Rect().also(node::getBoundsInScreen))
        node.performAction(AccessibilityNodeInfo.ACTION_FOCUS)
        val old = if (replace || node.isShowingHintText) "" else node.text?.toString().orEmpty()
        val value = Bundle().apply { putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, old + text) }
        if (!node.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, value)) throw Hands.Refused("This field does not accept text from Dost.")
        return "Done."
    }

    fun enter(number: Int): String {
        if (!find(number).performAction(AccessibilityAction.ACTION_IME_ENTER.id)) throw Hands.Refused("This field has no Enter. Look for a button.")
        return "Done."
    }

    fun key(name: String): String {
        val done = if (name == "enter") {
            val field = front().findFocus(AccessibilityNodeInfo.FOCUS_INPUT) ?: throw Hands.Refused("No field has the cursor.")
            field.performAction(AccessibilityAction.ACTION_IME_ENTER.id)
        } else {
            performGlobalAction(Hands.KEYS[name] ?: throw Hands.Refused("Dost does not know this key."))
        }
        if (!done) throw Hands.Refused("The phone did not accept this key.")
        return "Pressed ${name.replace('_', ' ')}."
    }

    fun scroll(down: Boolean): String {
        var best: AccessibilityNodeInfo? = null
        var size = 0
        fun visit(node: AccessibilityNodeInfo, depth: Int) {
            if (!node.isVisibleToUser || depth > 80) return
            if (node.isScrollable) {
                val area = Rect().also(node::getBoundsInScreen)
                if (area.width() * area.height() > size) {
                    size = area.width() * area.height()
                    best = node
                }
            }
            for (i in 0 until node.childCount) node.getChild(i)?.let { visit(it, depth + 1) }
        }
        visit(front(), 0)
        val list = best ?: throw Hands.Refused("Nothing on this screen scrolls.")
        val done = list.performAction(if (down) AccessibilityNodeInfo.ACTION_SCROLL_FORWARD else AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD)
        return if (done) "Scrolled ${if (down) "down" else "up"}." else "This is already the ${if (down) "end" else "start"}."
    }

    /** The screen without Dost, as a data URL. */
    fun picture(): String {
        front()
        val taken = CompletableFuture<Bitmap?>()
        hidePanelFor {
            takeScreenshot(Display.DEFAULT_DISPLAY, { it.run() }, object : TakeScreenshotCallback {
                override fun onSuccess(result: ScreenshotResult) {
                    result.hardwareBuffer.use { taken.complete(Bitmap.wrapHardwareBuffer(it, result.colorSpace)?.copy(Bitmap.Config.ARGB_8888, false)) }
                }

                override fun onFailure(code: Int) { taken.complete(null) }
            })
            runCatching { taken.get(5, TimeUnit.SECONDS) }
        }
        val picture = taken.getNow(null) ?: throw Hands.Refused("The phone did not allow a picture of the screen.")
        val scale = minOf(1f, 1600f / maxOf(picture.width, picture.height))
        val small = Bitmap.createScaledBitmap(picture, (picture.width * scale).toInt(), (picture.height * scale).toInt(), true)
        val jpeg = ByteArrayOutputStream().also { small.compress(Bitmap.CompressFormat.JPEG, 75, it) }
        return "data:image/jpeg;base64," + Base64.encodeToString(jpeg.toByteArray(), Base64.NO_WRAP)
    }

    // ------------------------------------------------------------ over the other apps

    private fun params(width: Int, height: Int, flags: Int) = LayoutParams(
        width, height, LayoutParams.TYPE_ACCESSIBILITY_OVERLAY, flags or LayoutParams.FLAG_NOT_FOCUSABLE or LayoutParams.FLAG_LAYOUT_IN_SCREEN, PixelFormat.TRANSLUCENT,
    )

    /** An orange frame around the item that Dost is about to use, so the user can see it coming. */
    @SuppressLint("RtlHardcoded") // The place on the screen counts from the left, also in Urdu.
    private fun ring(area: Rect) {
        if (area.isEmpty) return
        val edge = (4 * resources.displayMetrics.density).toInt()
        main.post {
            val frame = View(this).apply { setBackgroundResource(R.drawable.ring) }
            val place = params(area.width() + 2 * edge, area.height() + 2 * edge, LayoutParams.FLAG_NOT_TOUCHABLE or LayoutParams.FLAG_LAYOUT_NO_LIMITS).apply {
                gravity = Gravity.TOP or Gravity.LEFT
                x = area.left - edge
                y = area.top - edge
                layoutInDisplayCutoutMode = LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            }
            runCatching { windows.addView(frame, place) }
            main.postDelayed({ runCatching { windows.removeView(frame) } }, 260)
        }
        Thread.sleep(260)
    }

    private fun <T> hidePanelFor(work: () -> T): T {
        main.post { panel?.visibility = View.INVISIBLE }
        Thread.sleep(80)
        try {
            return work()
        } finally {
            main.post { panel?.visibility = View.VISIBLE }
        }
    }

    /** The panel is there while Dost works or listens and the user is in another app. */
    private fun showOrHide() {
        val wanted = !MainActivity.visible && (TalkService.running || Dost.busy)
        val old = panel
        if (wanted && old == null) {
            val margin = (8 * resources.displayMetrics.density).toInt()
            val place = params(resources.displayMetrics.widthPixels - 2 * margin, LayoutParams.WRAP_CONTENT, 0).apply {
                gravity = Gravity.BOTTOM
                y = margin * 3
            }
            val view = DostView(android.view.ContextThemeWrapper(this, R.style.Dost), overOthers = true)
            panel = view
            windows.addView(view, place)
        } else if (!wanted && old != null) {
            windows.removeView(old)
            panel = null
        }
    }

    companion object {
        /** The running service, or null while the user has it turned off. */
        @Volatile var now: HandsService? = null
            private set
    }

    /** For the tests. */
    fun panelView(): DostView? = panel
}
