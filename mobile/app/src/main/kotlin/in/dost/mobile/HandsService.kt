package `in`.dost.mobile

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.Rect
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.hardware.display.DisplayManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Base64
import android.view.ContextThemeWrapper
import android.view.Display
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.view.WindowInsets
import android.view.WindowManager.LayoutParams
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction
import android.view.accessibility.AccessibilityWindowInfo
import java.io.ByteArrayOutputStream
import java.util.concurrent.CompletableFuture
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import org.json.JSONArray
import org.json.JSONObject

/**
 * Reads and uses the app in front through the interface of screen readers, and owns the panel over other apps.
 * It looks at the screen only when the engine asks. The commands run on the thread of Hands, the panel on the main thread.
 */
class HandsService : AccessibilityService() {
    private val main = Handler(Looper.getMainLooper())
    /** Asked for each time: it holds the permission of the present connection, and Android can connect the same service again. */
    private val windows get() = getSystemService(WindowManager::class.java)

    /** The numbers of the items. The same item keeps its number, so the model can use an older view. */
    private val numbers = HashMap<AccessibilityNodeInfo, Int>()
    private val nodes = HashMap<Int, AccessibilityNodeInfo>()
    private var last = 0

    private var panel: PanelView? = null
    private var circle: View? = null
    private var circled: Rect? = null
    private val uncircle = Runnable { dropCircle() }
    private val watch: () -> Unit = ::showOrHide

    /** The phone turns. The pictures of the old and the new side move over each other for longer than a new window. */
    private val turn = object : DisplayManager.DisplayListener {
        private var side = -1
        override fun onDisplayChanged(id: Int) {
            val now = display().rotation
            if (now != side) moved = SystemClock.uptimeMillis() + 500
            side = now
        }

        override fun onDisplayAdded(id: Int) = Unit
        override fun onDisplayRemoved(id: Int) = Unit
    }

    /** The phone was locked or unlocked. */
    private val lock = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = Dost.changed()
    }

    override fun onServiceConnected() {
        if (now === this) {
            // The same service again. Android took the windows of the old connection away.
            panel?.let { runCatching { windows.removeViewImmediate(it) } }
            panel = null
            dropCircle()
        } else {
            now = this
            kotlin.concurrent.thread { runCatching { Hands.run(this, "apps", JSONObject()) } } // The first task needs the names of the apps.
            Dost.watchers += watch
            getSystemService(DisplayManager::class.java).registerDisplayListener(turn, main)
            registerReceiver(lock, IntentFilter(Intent.ACTION_SCREEN_OFF).apply { addAction(Intent.ACTION_SCREEN_ON); addAction(Intent.ACTION_USER_PRESENT) })
        }
        Dost.changed()
    }

    override fun onDestroy() {
        now = null
        Dost.watchers -= watch
        runCatching { unregisterReceiver(lock) }
        getSystemService(DisplayManager::class.java).unregisterDisplayListener(turn)
        panel?.let { runCatching { windows.removeView(it) } }
        panel = null
        dropCircle()
        // Over other apps nobody would see any more that Dost listens.
        if (Dost.wanted && !MainActivity.visible) Talk.end(this)
        Dost.changed()
        super.onDestroy()
    }

    /** When a window came or changed last. Dost does not follow what the user does: it keeps only this time, for pictures. */
    @Volatile private var moved = 0L

    override fun onAccessibilityEvent(event: AccessibilityEvent) {
        if (event.packageName != packageName) moved = SystemClock.uptimeMillis()
    }

    override fun onInterrupt() = Unit

    // ------------------------------------------------------------ reading

    private fun front(): AccessibilityNodeInfo {
        var root: AccessibilityNodeInfo? = null
        // Between two apps there is no window for a moment. The panel of Dost can have the cursor, and it is not the app in front.
        for (turn in 0 until 6) {
            root = rootInActiveWindow?.takeIf { it.packageName != packageName } ?: appWindow()?.root
            if (root != null) break
            Thread.sleep(120)
        }
        if (root == null) throw Hands.Refused("No app is in front, or it hides its screen.")
        if (root.packageName == packageName) throw Hands.Refused("Dost itself is in front. Open the app that the user means.")
        return root
    }

    private fun appWindow() = getWindows().filter { it.type == AccessibilityWindowInfo.TYPE_APPLICATION }.let { all -> all.firstOrNull { it.isActive } ?: all.firstOrNull() }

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
        // Without this, each item is a question to the other app, and a full page needs half a second.
        fun child(node: AccessibilityNodeInfo, i: Int) =
            if (Build.VERSION.SDK_INT >= 33) node.getChild(i, AccessibilityNodeInfo.FLAG_PREFETCH_DESCENDANTS_HYBRID) else node.getChild(i)
        fun visit(node: AccessibilityNodeInfo, parent: Int, depth: Int) {
            if (!node.isVisibleToUser || items.length() >= 1500 || depth > 80) return
            val place = items.length()
            items.put(item(node, parent))
            for (i in 0 until node.childCount) child(node, i)?.let { visit(it, place, depth + 1) }
        }
        visit(start, -1, 0)
        val app = start.packageName?.toString().orEmpty()
        val name = runCatching { packageManager.getApplicationLabel(packageManager.getApplicationInfo(app, 0)).toString() }.getOrDefault(app)
        val title = getWindows().firstOrNull { it.id == start.windowId }?.title?.toString().orEmpty()
        return JSONObject().put("app", name).put("package", app).put("title", title).put("items", items)
            .put("width", resources.displayMetrics.widthPixels).put("height", resources.displayMetrics.heightPixels)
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
        if (node.isClickable) Rect().also(node::getBoundsInScreen).let { put("box", JSONArray(listOf(it.left, it.top, it.right, it.bottom))) }
    }

    // ------------------------------------------------------------ using

    fun click(number: Int): String {
        val node = find(number)
        if (!node.isEnabled) throw Hands.Refused("This item is disabled.")
        val area = Rect().also(node::getBoundsInScreen)
        val target = generateSequence(node) { it.parent }.firstOrNull { it.isClickable }
        if (Calls.active && listOfNotNull(node, target).any(::changesCall)) throw Hands.Refused("The user is in a call, and Dost never ends, mutes or holds a call. The user must tap this.")
        ring(area)
        if (target?.performAction(AccessibilityNodeInfo.ACTION_CLICK) == true) return "Done."
        // Some apps accept only a real touch.
        val touch = Path().apply { moveTo(area.exactCenterX(), area.exactCenterY()) }
        hidePanelFor {
            if (!touch(GestureDescription.StrokeDescription(touch, 0, 60))) throw Hands.Refused("The app did not accept the tap.")
        }
        return "Done."
    }

    private fun changesCall(node: AccessibilityNodeInfo) =
        listOfNotNull(node.text, node.contentDescription, node.viewIdResourceName?.substringAfter('/')?.replace('_', ' ')).any { it.length < 40 && CALL.containsMatchIn(it) }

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

    /**
     * Up and down is a finger that moves over the screen, because apps for short videos turn their pages only for that. `quick` is a flick,
     * for a feed. Otherwise the finger rests before it leaves, so a list does not run on past things that Dost did not read.
     */
    fun scroll(direction: String, quick: Boolean): String {
        val root = front()
        if (direction == "left" || direction == "right") return sideways(root, direction == "right")
        val screen = Rect().also(root::getBoundsInScreen)
        val lists = lists(root).filter { it.second.width() >= screen.width() / 2 && it.second.height() >= screen.height() / 4 }
        // At the top, a finger that moves down loads the page again, and a form there would lose its text.
        if (direction == "up" && lists.isNotEmpty() && lists.none { can(it.first, AccessibilityAction.ACTION_SCROLL_BACKWARD, AccessibilityAction.ACTION_SCROLL_UP, AccessibilityAction.ACTION_PAGE_UP) }) return "This is already the start."
        val area = Rect(lists.maxByOrNull { it.second.width() * it.second.height() }?.second ?: screen)
        // A finger on the keyboard would write.
        getWindows().firstOrNull { it.type == AccessibilityWindowInfo.TYPE_INPUT_METHOD }?.let { keys ->
            val top = Rect().also(keys::getBoundsInScreen).top
            if (top > area.top) area.bottom = minOf(area.bottom, top)
        }
        val (low, high) = area.top + area.height() * .78f to area.top + area.height() * .2f
        val before = print(root)
        if (direction == "down") drag(area.exactCenterX(), low, high, quick) else drag(area.exactCenterX(), high, low, quick)
        Thread.sleep(if (quick) 700 else 250)
        return if (print(front()) == before) "$STILL This can be the ${if (direction == "down") "end" else "start"}." else "Scrolled $direction."
    }

    private fun lists(root: AccessibilityNodeInfo) = buildList {
        fun visit(node: AccessibilityNodeInfo, depth: Int) {
            if (!node.isVisibleToUser || depth > 80) return
            if (node.isScrollable) add(node to Rect().also(node::getBoundsInScreen))
            for (i in 0 until node.childCount) node.getChild(i)?.let { visit(it, depth + 1) }
        }
        visit(root, 0)
    }

    private fun can(node: AccessibilityNodeInfo, vararg actions: AccessibilityAction) = actions.any(node.actionList::contains)

    /** The app itself moves here. A finger that goes sideways over a list can delete a mail. */
    private fun sideways(root: AccessibilityNodeInfo, right: Boolean): String {
        val exact = if (right) listOf(AccessibilityAction.ACTION_PAGE_RIGHT, AccessibilityAction.ACTION_SCROLL_RIGHT) else listOf(AccessibilityAction.ACTION_PAGE_LEFT, AccessibilityAction.ACTION_SCROLL_LEFT)
        val next = if (right) AccessibilityAction.ACTION_SCROLL_FORWARD else AccessibilityAction.ACTION_SCROLL_BACKWARD
        for ((node, _) in lists(root).sortedByDescending { it.second.width() * it.second.height() }) {
            val flat = node.className?.let { "ViewPager" in it || "HorizontalScrollView" in it } == true
            val action = exact.firstOrNull { can(node, it) } ?: next.takeIf { flat && can(node, it) } ?: continue
            if (node.performAction(action.id)) return "Scrolled ${if (right) "right" else "left"}."
        }
        throw Hands.Refused("Nothing on this screen moves ${if (right) "right" else "left"}. Look for a tab or a button.")
    }

    /** All texts and their places. It is the same only when nothing moved. */
    private fun print(root: AccessibilityNodeInfo): Int {
        var hash = 1
        fun visit(node: AccessibilityNodeInfo, depth: Int) {
            if (!node.isVisibleToUser || depth > 80) return
            hash = 31 * hash + listOf(node.text?.toString(), node.contentDescription?.toString(), Rect().also(node::getBoundsInScreen)).hashCode()
            for (i in 0 until node.childCount) node.getChild(i)?.let { visit(it, depth + 1) }
        }
        visit(root, 0)
        return hash
    }

    private fun drag(x: Float, from: Float, to: Float, quick: Boolean) {
        val way = Path().apply { moveTo(x, from); lineTo(x, to) }
        val move = GestureDescription.StrokeDescription(way, 0, if (quick) 160 else 320, !quick)
        val work = {
            val done = touch(move) && (quick || touch(move.continueStroke(Path().apply { moveTo(x, to) }, 0, 120, false)))
            if (!done) throw Hands.Refused("The app did not accept the finger. Perhaps the user touched the screen.")
        }
        // In a feed the panel must not blink at every turn, so it goes only when it is in the way.
        if (panelIn(Rect(x.toInt() - 1, minOf(from, to).toInt(), x.toInt() + 1, maxOf(from, to).toInt()))) hidePanelFor(work) else work()
    }

    /** A finger in a picture, for example in a game: a tap, or it takes a thing, moves it and lets go. A game needs a moment to see each of the three. */
    fun stroke(x: Float, y: Float, toX: Float, toY: Float, ms: Long): String {
        // A picture has no names, so look at what is under the finger.
        if (Calls.active && ends(front(), Rect(minOf(x, toX).toInt() - 2, minOf(y, toY).toInt() - 2, maxOf(x, toX).toInt() + 2, maxOf(y, toY).toInt() + 2))) throw Hands.Refused("The user is in a call, and Dost never ends, mutes or holds a call. The user must tap this.")
        fun path(fromX: Float, fromY: Float, x: Float, y: Float) = Path().apply { moveTo(fromX, fromY); if (fromX != x || fromY != y) lineTo(x, y) }
        val work = {
            val done = if (x == toX && y == toY) {
                touch(GestureDescription.StrokeDescription(path(x, y, x, y), 0, ms.coerceIn(40, 10_000)))
            } else {
                val down = GestureDescription.StrokeDescription(path(x, y, x, y), 0, 120, true)
                touch(down) && down.continueStroke(path(x, y, toX, toY), 0, ms.coerceIn(100, 5000), true).let { move -> touch(move) && touch(move.continueStroke(path(toX, toY, toX, toY), 0, 200, false)) }
            }
            if (!done) throw Hands.Refused("The app did not accept the finger. Perhaps the user touched the screen.")
        }
        if (panelIn(Rect(minOf(x, toX).toInt() - 1, minOf(y, toY).toInt() - 1, maxOf(x, toX).toInt() + 1, maxOf(y, toY).toInt() + 1))) hidePanelFor(work) else work()
        return "Done."
    }

    private fun ends(node: AccessibilityNodeInfo, area: Rect): Boolean {
        if (!node.isVisibleToUser || !Rect.intersects(area, Rect().also(node::getBoundsInScreen))) return false
        return node.isClickable && changesCall(node) || (0 until node.childCount).any { i -> node.getChild(i)?.let { ends(it, area) } == true }
    }

    /** False when the phone or a finger of the user stopped it. */
    private fun touch(stroke: GestureDescription.StrokeDescription): Boolean {
        val done = CompletableFuture<Boolean>()
        val answer = object : GestureResultCallback() {
            override fun onCompleted(gesture: GestureDescription?) { done.complete(true) }
            override fun onCancelled(gesture: GestureDescription?) { done.complete(false) }
        }
        dispatchGesture(GestureDescription.Builder().addStroke(stroke).build(), answer, main)
        return runCatching { done.get(2, TimeUnit.SECONDS) }.getOrDefault(false)
    }

    // ------------------------------------------------------------ pictures

    /** The screen without Dost, as a data URL. It is the app that is in front now: when another one comes or the phone turns, Dost looks again. */
    fun picture(): String {
        val picture = capture(null)
        val scale = minOf(1f, 1600f / maxOf(picture.width, picture.height))
        return "data:image/jpeg;base64," + jpeg(Bitmap.createScaledBitmap(picture, (picture.width * scale).toInt(), (picture.height * scale).toInt(), true), 75)
    }

    /** The screen for the model that chooses the next step. It comes with each step, so the panel does not blink for it: a grey box covers it. */
    fun glance(): String {
        val picture = capture(null, cover = true)
        val scale = minOf(1f, 1024f / maxOf(picture.width, picture.height))
        return "data:image/jpeg;base64," + jpeg(Bitmap.createScaledBitmap(picture, (picture.width * scale).toInt(), (picture.height * scale).toInt(), true), 70)
    }

    /** The screen in its full size, so that a place in the picture is a place for the finger. With `only`, that part of it: then the panel stays when it is not in there, and does not blink in each turn of a game. */
    fun shot(only: Rect?): JSONObject {
        val picture = capture(only)
        val part = Rect(0, 0, picture.width, picture.height)
        if (only != null && !part.intersect(only)) throw Hands.Refused("This part is not on the screen any more.")
        val cut = Bitmap.createBitmap(picture, part.left, part.top, part.width(), part.height())
        return JSONObject().put("image", jpeg(cut, 88)).put("left", part.left).put("top", part.top)
    }

    private fun jpeg(picture: Bitmap, quality: Int): String =
        Base64.encodeToString(ByteArrayOutputStream().also { picture.compress(Bitmap.CompressFormat.JPEG, quality, it) }.toByteArray(), Base64.NO_WRAP)

    private fun panelIn(area: Rect): Boolean {
        val view = panel ?: return false
        val place = IntArray(2).also(view::getLocationOnScreen)
        return Rect.intersects(area, Rect(place[0], place[1], place[0] + view.width, place[1] + view.height))
    }

    private fun capture(only: Rect?, cover: Boolean = false): Bitmap {
        var why = "The phone did not allow a picture of the screen."
        for (turn in 0 until 5) {
            settle()
            val app = front()
            val area = Rect().also(app::getBoundsInScreen)
            val (began, turned) = SystemClock.uptimeMillis() to display().rotation
            val (picture, problem) = if (!cover && (only == null || circle != null || panelIn(only))) withoutPanel(::take) else take()
            if (picture == null) {
                when (problem) {
                    ERROR_TAKE_SCREENSHOT_NO_ACCESSIBILITY_ACCESS -> throw Hands.Refused("Android does not let Dost take pictures of the screen any more. The user must turn Dost off and on again in the Accessibility settings.")
                    ERROR_SECURE -> throw Hands.Refused(PROTECTED)
                    // Android allows about three pictures in a second, and on Android 11 one.
                    else -> Thread.sleep(if (problem == ERROR_TAKE_SCREENSHOT_INTERVAL_TIME_SHORT) 450 else 250)
                }
                continue
            }
            if (display().rotation != turned || moved > began || front().packageName != app.packageName) {
                why = "The screen changed again and again, so there is no picture of it. Read the screen first."
                continue
            }
            if (black(picture, area)) throw Hands.Refused(PROTECTED)
            return if (cover) covered(picture) else picture
        }
        throw Hands.Refused(why)
    }

    private fun covered(picture: Bitmap): Bitmap {
        val view = panel ?: return picture
        val place = IntArray(2).also(view::getLocationOnScreen)
        val copy = picture.copy(Bitmap.Config.ARGB_8888, true)
        val grey = android.graphics.Paint().apply { color = android.graphics.Color.GRAY }
        android.graphics.Canvas(copy).drawRect(place[0].toFloat(), place[1].toFloat(), (place[0] + view.width).toFloat(), (place[1] + view.height).toFloat(), grey)
        return copy
    }

    private fun display() = getSystemService(DisplayManager::class.java).getDisplay(Display.DEFAULT_DISPLAY)

    /** A window that comes in still moves for a moment. Waits until there was none for 350 ms, but not for ever. */
    private fun settle() {
        val end = SystemClock.uptimeMillis() + 2000
        while (SystemClock.uptimeMillis().let { it - moved < 350 && it < end }) Thread.sleep(40)
    }

    private fun take(): Pair<Bitmap?, Int> {
        val taken = CompletableFuture<Pair<Bitmap?, Int>>()
        takeScreenshot(Display.DEFAULT_DISPLAY, { it.run() }, object : TakeScreenshotCallback {
            override fun onSuccess(result: ScreenshotResult) {
                result.hardwareBuffer.use { taken.complete(Bitmap.wrapHardwareBuffer(it, result.colorSpace)?.copy(Bitmap.Config.ARGB_8888, false) to 0) }
            }

            override fun onFailure(code: Int) { taken.complete(null to code) }
        })
        return runCatching { taken.get(5, TimeUnit.SECONDS) }.getOrDefault(null to 0)
    }

    /** Android paints an app that protects its screen black, for example a bank. A black photo or a dark page has other colours too. */
    private fun black(picture: Bitmap, area: Rect): Boolean {
        val inside = Rect(area).apply { inset(width() / 12, height() / 8) }
        if (!inside.intersect(0, 0, picture.width, picture.height)) return false
        val steps = 0 until 24
        return steps.all { y -> steps.all { x -> picture.getPixel(inside.left + inside.width() * x / 24, inside.top + inside.height() * y / 24) and 0xFFFFFF == Color.BLACK and 0xFFFFFF } }
    }

    /** The panel and the circle are not in the picture. They stay windows and only lose their pixels, and this waits until the screen shows that. */
    private fun <T> withoutPanel(work: () -> T): T {
        var hidden = listOf<View>()
        val ready = CountDownLatch(1)
        main.post {
            hidden = listOfNotNull(panel, circle).filter { it.isAttachedToWindow }
            if (hidden.isEmpty()) return@post ready.countDown()
            val left = AtomicInteger(hidden.size)
            for (view in hidden) {
                view.animate().cancel()
                view.viewTreeObserver.registerFrameCommitCallback { if (left.decrementAndGet() == 0) ready.countDown() }
                view.alpha = 0f
                view.invalidate()
            }
        }
        // After the commit, the frame needs one or two turns of the display.
        if (ready.await(600, TimeUnit.MILLISECONDS) && hidden.isEmpty()) return work()
        Thread.sleep(60)
        try {
            return work()
        } finally {
            main.post {
                for (view in hidden) view.apply {
                    alpha = 1f
                    translationY = 0f
                    scaleX = 1f
                    scaleY = 1f
                }
            }
        }
    }

    // ------------------------------------------------------------ over the other apps

    private fun params(width: Int, height: Int, flags: Int) = LayoutParams(
        width, height, LayoutParams.TYPE_ACCESSIBILITY_OVERLAY, flags or LayoutParams.FLAG_NOT_FOCUSABLE or LayoutParams.FLAG_LAYOUT_IN_SCREEN, PixelFormat.TRANSLUCENT,
    )

    /** Draws a frame around a place on the screen. It lets every touch through. On the main thread. */
    private fun frame(area: Rect, space: Int, look: Drawable?): View {
        val edge = (space * resources.displayMetrics.density).toInt()
        val frame = View(this).apply { background = look }
        val place = params(area.width() + 2 * edge, area.height() + 2 * edge, LayoutParams.FLAG_NOT_TOUCHABLE or LayoutParams.FLAG_LAYOUT_NO_LIMITS).apply {
            gravity = Gravity.TOP or Gravity.LEFT
            x = area.left - edge
            y = area.top - edge
            layoutInDisplayCutoutMode = LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
        }
        runCatching { windows.addView(frame, place) }
        return frame
    }

    /** A frame around the item that Dost is about to use, so the user can see it coming. */
    private fun ring(area: Rect) {
        if (area.isEmpty) return
        main.post {
            dropCircle()
            val frame = frame(area, 4, getDrawable(R.drawable.ring))
            main.postDelayed({ runCatching { windows.removeView(frame) } }, 260)
        }
        Thread.sleep(260)
    }

    /** A circle in the colour of the bird, for "where is it?" and for a lesson. */
    fun circle(number: Int, seconds: Long): String {
        val area = Rect().also(find(number)::getBoundsInScreen)
        if (area.isEmpty) throw Hands.Refused("This item is not in view. Scroll to it first.")
        main.post {
            main.removeCallbacks(uncircle)
            // A lesson asks again and again. The same circle must not flicker.
            if (area != circled) {
                dropCircle()
                val density = resources.displayMetrics.density
                val look = GradientDrawable().apply {
                    setStroke((5 * density).toInt(), Birds.look(Dost.choice).accent)
                    cornerRadius = minOf(area.height() / 2f + 10 * density, 40 * density)
                }
                circle = frame(area, 10, look).apply {
                    alpha = 0f
                    scaleX = .86f
                    scaleY = .86f
                    animate().alpha(1f).scaleX(1f).scaleY(1f).setDuration(360).setInterpolator(Feel.CURVE)
                }
                circled = area
            }
            main.postDelayed(uncircle, seconds * 1000)
        }
        return "Done."
    }

    fun wipe(): String {
        main.post(uncircle)
        return "Done."
    }

    private fun dropCircle() {
        circle?.let { old -> old.animate().alpha(0f).setDuration(160).withEndAction { runCatching { windows.removeView(old) } } }
        circle = null
        circled = null
    }

    private fun <T> hidePanelFor(work: () -> T): T {
        main.post {
            panel?.visibility = View.INVISIBLE
            circle?.visibility = View.INVISIBLE
        }
        Thread.sleep(80)
        try {
            return work()
        } finally {
            main.post {
                panel?.visibility = View.VISIBLE
                circle?.visibility = View.VISIBLE
            }
        }
    }

    /** The panel is there while the user is in another app and Dost has something to show. */
    private fun showOrHide() {
        // On the lock screen anybody could use it.
        val wanted = !MainActivity.visible && Dost.open && !Assistant.locked(this)
        val old = panel
        if (wanted && old == null) {
            val margin = (8 * resources.displayMetrics.density).toInt()
            val place = params(0, LayoutParams.WRAP_CONTENT, 0).apply { y = height() }
            val view = PanelView(ContextThemeWrapper(this, R.style.Panel), inApp = false)
            view.sit(places.getBoolean("right", false))
            var from = 0
            var pulled = false
            view.onPull = pull@{ x, far, end ->
                val now = view.layoutParams as? LayoutParams ?: return@pull
                if (!pulled) from = now.y
                pulled = !end
                val top = resources.displayMetrics.heightPixels - view.height
                now.y = (from - far.toInt()).coerceIn(margin, maxOf(margin, top - margin))
                if (view.isAttachedToWindow) windows.updateViewLayout(view, now)
                if (!end) return@pull
                val right = x > resources.displayMetrics.widthPixels / 2
                view.sit(right)
                wide(view, now, right)
                windows.updateViewLayout(view, now)
                // As a part of the screen, because the phone can turn.
                places.edit().putFloat(high(), now.y.toFloat() / resources.displayMetrics.heightPixels).putBoolean("right", right).apply()
            }
            view.onSmall = {
                val now = view.layoutParams as? LayoutParams
                if (now != null && view.isAttachedToWindow) {
                    wide(view, now)
                    windows.updateViewLayout(view, now)
                }
            }
            wide(view, place)
            try {
                windows.addView(view, place)
            } catch (error: WindowManager.BadTokenException) {
                return // The connection just ended. The next one shows the panel.
            }
            panel = view
            typing = false
            view.enter()
        } else if (!wanted && old != null) {
            panel = null
            // In the app itself the other panel takes over at once.
            if (MainActivity.visible) windows.removeView(old) else old.leave { runCatching { windows.removeView(old) } }
        }
        followTyping()
        if (inCall == Calls.active) return
        inCall = Calls.active
        val view = panel?.takeIf { !typing && it.isAttachedToWindow } ?: return
        windows.updateViewLayout(view, (view.layoutParams as LayoutParams).apply { y = height() })
    }

    /** The small panel stands at the side of the bird. The other one takes the whole width. */
    private fun wide(view: PanelView, place: LayoutParams, right: Boolean = places.getBoolean("right", false)) {
        val dp = resources.displayMetrics.density
        place.width = if (view.small) (PanelView.SMALL * dp).toInt() else resources.displayMetrics.widthPixels - (16 * dp).toInt()
        place.gravity = Gravity.BOTTOM or if (right) Gravity.RIGHT else Gravity.LEFT
        place.x = (8 * dp).toInt()
    }

    /** Where the user put the bird. */
    private val places by lazy { getSharedPreferences("panel", MODE_PRIVATE) }

    /** Every app for calls has its red button at the bottom, and the panel must not cover it. So a call has a place of its own. */
    private fun high() = if (Calls.active) "highInCall" else "high"
    private var inCall = false

    private fun height(): Int {
        val margin = (16 * resources.displayMetrics.density).toInt()
        return (places.getFloat(high(), if (Calls.active) .32f else 0f) * resources.displayMetrics.heightPixels).toInt().coerceIn(margin, resources.displayMetrics.heightPixels * 4 / 5)
    }

    /** The phone turned. */
    override fun onConfigurationChanged(new: Configuration) {
        super.onConfigurationChanged(new)
        val view = panel ?: return
        val place = view.layoutParams as LayoutParams
        wide(view, place)
        if (!typing) place.y = height()
        windows.updateViewLayout(view, place)
    }

    private var typing = false

    /** Only while the user types, the panel takes the keys and stands on the keyboard. At other times they belong to the app in front. */
    private fun followTyping() {
        val view = panel ?: return
        if (typing == Dost.writing) return
        typing = Dost.writing
        val place = view.layoutParams as LayoutParams
        place.flags = if (typing) place.flags and LayoutParams.FLAG_NOT_FOCUSABLE.inv() or LayoutParams.FLAG_NOT_TOUCH_MODAL else place.flags or LayoutParams.FLAG_NOT_FOCUSABLE
        place.y = if (typing) (8 * resources.displayMetrics.density).toInt() else height()
        place.fitInsetsTypes = if (typing) WindowInsets.Type.ime() else 0
        windows.updateViewLayout(view, place)
    }

    companion object {
        /** ERROR_TAKE_SCREENSHOT_SECURE_WINDOW. The name is only in Android 14 and newer. */
        private const val ERROR_SECURE = 6
        private const val STILL = "Nothing moved on the screen."
        private const val PROTECTED = "This app protects its screen, so Android gives no picture of it. Use read_screen, or ask the user what they see."
        private val CALL = Regex("\\b(end|leave|hang|decline|reject|disconnect|mute|unmute|hold|hangup|endcall|microphone|mic)\\b", RegexOption.IGNORE_CASE)

        /** The running service, or null while the user has it turned off. */
        @Volatile var now: HandsService? = null
            private set
    }

    /** For the tests. */
    fun panelView(): PanelView? = panel
}
