package `in`.dost.mobile

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Color
import android.net.Uri
import android.os.SystemClock
import android.util.AttributeSet
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.animation.OvershootInterpolator
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import kotlin.math.hypot

/** The bird on its branch, with what Dost says and asks. The same one is over other apps and in the app of Dost. */
@SuppressLint("ViewConstructor")
class PanelView(context: Context, private val inApp: Boolean) : LinearLayout(context) {
    private val watch: () -> Unit = ::draw
    /** What elder mode shows in place of the bubble and the branch. */
    private val elder = ElderView(context)

    init {
        orientation = VERTICAL
        Birds.load(context)
        inflate(context, R.layout.panel, this)
        addView(elder, 0, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT).apply { bottomMargin = (6 * resources.displayMetrics.density).toInt() })
        press(R.id.talk) { Talk.toggle(context) }
        press(R.id.type) { Dost.write(!Dost.writing) }
        press(R.id.send) { send() }
        find<EditText>(R.id.message).setOnEditorActionListener { _, action, _ -> (action == EditorInfo.IME_ACTION_SEND).also { if (it) send() } }
        press(R.id.close) { Talk.end(context) }
        press(R.id.yes) {
            if (guards()) return@press if (Dost.warning != null) Dost.dismiss() else Talk.guard(context)
            if (Dost.question == null && Dost.lesson != null) Dost.stopAll() else Dost.press("yes")
        }
        press(R.id.no) { if (guards()) Dost.refuseGuard() else Dost.press("no") }
        press(R.id.source) {
            val url = Uri.parse(Dost.source?.url ?: return@press)
            if (url.scheme == "https" || url.scheme == "http") runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, url).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
        }
        press(R.id.caption) { context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
    }

    /** A warning about a call, or the offer to listen to it. A question that waits comes first. */
    private fun guards() = Dost.question == null && (Dost.warning != null || Dost.guard == Dost.Guard.ASKS)

    /** The user pulls the panel to another place: how far from the start, and if the finger is up now. Only over other apps. */
    var onPull: ((x: Float, y: Float, end: Boolean) -> Unit)? = null
        @SuppressLint("ClickableViewAccessibility") set(work) {
            field = work
            val far = ViewConfiguration.get(context).scaledTouchSlop
            var (x, y) = 0f to 0f
            var pulls = false
            // A short touch still does what it did before.
            val hand = OnTouchListener { view, event ->
                when (event.actionMasked) {
                    MotionEvent.ACTION_DOWN -> {
                        view.parent.requestDisallowInterceptTouchEvent(true) // Elder mode can scroll.
                        x = event.rawX
                        y = event.rawY
                        pulls = false
                    }
                    MotionEvent.ACTION_MOVE -> {
                        if (!pulls && hypot(event.rawX - x, event.rawY - y) > far) {
                            pulls = true
                            Feel.play(view, "tick")
                        }
                        if (pulls) work?.invoke(event.rawX - x, event.rawY - y, false)
                    }
                    MotionEvent.ACTION_UP -> if (pulls) work?.invoke(event.rawX, event.rawY - y, true) else if (small) {
                        calm = 0 // A touch makes it large again.
                        draw()
                    } else view.performClick()
                    MotionEvent.ACTION_CANCEL -> if (pulls) work?.invoke(x, event.rawY - y, true)
                }
                true
            }
            for (id in listOf(R.id.bird, R.id.branch, R.id.caption, R.id.elder_bird, R.id.elder_state)) find<View>(id).setOnTouchListener(hand)
        }

    /** The bird sits at the left or at the right end of its branch, and looks at the words. */
    fun sit(right: Boolean) {
        find<View>(R.id.perch).layoutDirection = if (right) LAYOUT_DIRECTION_RTL else LAYOUT_DIRECTION_LTR
        find<View>(R.id.caption).textDirection = TEXT_DIRECTION_LTR
        find<BirdView>(R.id.bird).turned = right
    }

    /** Over other apps, a Dost that only listens is as small as on the desktop: the bird, the microphone and a short branch. */
    var onSmall: (() -> Unit)? = null
    var small = false; private set
    private var calm = 0L
    private val shrink = Runnable(::draw)

    private fun size(quiet: Boolean) {
        val now = SystemClock.uptimeMillis()
        if (!quiet || onSmall == null) calm = 0 else if (calm == 0L) calm = now
        removeCallbacks(shrink)
        val left = calm + CALM_FOR - now
        val on = calm > 0 && left <= 0
        if (calm > 0 && left > 0) postDelayed(shrink, left)
        for (id in listOf(R.id.type, R.id.close)) shown(id, !on && !(id == R.id.type && inApp))
        find<View>(R.id.caption).visibility = if (on) GONE else VISIBLE
        if (on == small) return
        small = on
        onSmall?.invoke()
    }

    private fun <T : View> find(id: Int): T = findViewById(id)

    private fun press(id: Int, work: () -> Unit) = find<View>(id).setOnClickListener {
        Feel.play(it, "tap")
        work()
    }

    private fun send() {
        val words = find<EditText>(R.id.message).text.toString().trim()
        if (words.isEmpty()) return
        find<EditText>(R.id.message).setText("")
        Dost.write(false)
        // The keyboard goes away first, so that Dost sees the app and not its own field.
        postDelayed({ Dost.submit(words) }, 400)
    }

    private var typing = false

    /** The field gets the cursor and the keyboard when its window can have them. */
    private fun write(on: Boolean) {
        shown(R.id.write, on)
        val field = find<EditText>(R.id.message)
        field.hint = if (Dost.elder) Words.of("Type here") else context.getString(if (Calls.active) R.string.write_call else R.string.write_hint)
        field.textSize = if (Dost.elder) 22f else 16f
        if (on == typing) return
        typing = on
        val keys = context.getSystemService(InputMethodManager::class.java)
        if (!on) {
            keys.hideSoftInputFromWindow(windowToken, 0)
            return field.clearFocus()
        }
        postDelayed({
            if (typing && field.requestFocus()) keys.showSoftInput(field, 0)
        }, 250)
    }

    /** Comes up from the lower edge, as the pages come in. */
    fun enter() {
        visibility = VISIBLE
        alpha = 0f
        translationY = 48 * resources.displayMetrics.density
        animate().alpha(1f).translationY(0f).setDuration(360).setInterpolator(Feel.CURVE).withEndAction(null)
    }

    fun leave(then: () -> Unit) {
        animate().alpha(0f).translationY(32 * resources.displayMetrics.density).setDuration(200).setInterpolator(Feel.CURVE).withEndAction(then)
    }

    private var said: String? = null
    private var heard = false

    /** New words come up softly. */
    private fun arrive(words: String?) {
        if (words == said) return
        said = words
        if (words.isNullOrEmpty()) return
        find<View>(if (find<View>(R.id.bubble).visibility == VISIBLE) R.id.words else R.id.bubble).apply {
            alpha = 0f
            translationY = 10 * resources.displayMetrics.density
            animate().alpha(1f).translationY(0f).setDuration(320).setInterpolator(Feel.CURVE)
        }
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        Dost.watchers += watch
        draw()
    }

    override fun onDetachedFromWindow() {
        Dost.watchers -= watch
        super.onDetachedFromWindow()
    }

    private fun color(button: View, face: Int, words: Int) {
        button.backgroundTintList = ColorStateList.valueOf(face)
        if (button is ImageButton) button.imageTintList = ColorStateList.valueOf(words) else (button as Button).setTextColor(words)
    }

    private fun shown(id: Int, on: Boolean) = find<View>(id).apply { visibility = if (on) VISIBLE else GONE }

    /** The panel of elder mode, with the field for typing under it when the microphone does not work. */
    private fun drawElder() {
        shown(R.id.bubble, false)
        size(false)
        write(Dost.writing && inApp == MainActivity.visible)
        elder.draw()
        keepScreenOn = Dost.state != "idle"
        if (inApp == MainActivity.visible) Feel.follow(this)
    }

    private fun draw() {
        elder.visibility = if (Dost.elder) VISIBLE else GONE
        shown(R.id.perch, !Dost.elder)
        if (Dost.elder) return drawElder()
        val look = Birds.look(Dost.choice)
        val (cream, raised) = context.getColor(R.color.cream) to context.getColor(R.color.raised)
        find<BirdView>(R.id.bird).show(look, Dost.state, Dost.listening)

        // One question at a time: for permission, for a lesson, or after a pause. Without one, the last answer.
        val last = Dost.lines.lastOrNull { it.kind == "dost" || it.kind == "error" }.takeIf { !Dost.folded && Dost.lines.lastOrNull()?.kind != "user" && (Dost.state == "speaking" || !Dost.busy || Dost.listening) }
        val lesson = Dost.lesson
        // The user hears the answer. Its words come only when there is no voice. An error is always in writing.
        val answer = Dost.lines.lastOrNull { it.kind == "dost" }?.text.takeIf { Dost.written }
        val told = when {
            last?.kind == "error" && last.text.startsWith("No sound:") -> listOfNotNull(answer, last.text).joinToString("\n\n")
            last?.kind == "error" -> last.text
            else -> answer.takeIf { last != null }
        }
        val guards = guards()
        val warning = Dost.warning.takeIf { guards }
        val guarded = if (!guards) null else warning?.let { (sure, why) -> context.getString(if (sure) R.string.guard_danger else R.string.guard_careful, why) } ?: context.getString(R.string.guard_ask)
        val words = Dost.question ?: guarded ?: lesson?.getString("say") ?: Dost.paused ?: told
        val asks = guards || Dost.question != null || lesson != null || Dost.paused != null
        arrive(words)
        // On its side, a phone has room for the keyboard and the field, and not for the last answer too.
        val low = Dost.writing && !asks && resources.configuration.screenHeightDp < 500
        val opens = !asks && last?.kind == "dost" && Dost.source != null
        shown(R.id.bubble, (!words.isNullOrEmpty() || opens) && !low)
        shown(R.id.scroll, !words.isNullOrEmpty())
        find<TextView>(R.id.words).apply {
            text = words
            setTextColor(if (warning != null || !asks && last?.kind == "error" && !last.text.startsWith("No sound:")) context.getColor(R.color.alarm) else cream)
        }
        size(!asks && words.isNullOrEmpty() && !opens && !Dost.writing && Dost.state == "idle" && Dost.live.isEmpty() && (Dost.listening || Dost.muted))
        write(Dost.writing && inApp == MainActivity.visible)
        color(find(R.id.type), if (Dost.writing) raised else Color.TRANSPARENT, cream)
        color(find(R.id.send), look.accent, look.onAccent)
        shown(R.id.title, Dost.question == null && !guards && lesson != null)
        find<TextView>(R.id.title).text = lesson?.let { "Step ${it.getInt("step")} of ${it.getInt("steps")}" }
        shown(R.id.buttons, asks)
        shown(R.id.no, warning == null && (guards || Dost.question != null || lesson == null))
        val (yes, no) = when {
            Dost.question != null -> Dost.buttons
            warning != null -> context.getString(R.string.guard_seen) to ""
            guards -> context.getString(R.string.guard_yes) to context.getString(R.string.guard_no)
            lesson != null -> context.getString(R.string.end_lesson) to ""
            else -> context.getString(R.string.go_on) to context.getString(R.string.end_task)
        }
        find<Button>(R.id.yes).apply {
            text = yes
            // A yes to a question is always green, whatever colour the bird has.
            when {
                Dost.question != null -> color(this, 0xFF2F9560.toInt(), Color.WHITE)
                lesson != null && !guards -> color(this, raised, cream)
                else -> color(this, look.accent, look.onAccent)
            }
        }
        find<Button>(R.id.no).apply {
            text = no
            color(this, raised, cream)
        }
        shown(R.id.source, opens)
        find<Button>(R.id.source).apply {
            text = Dost.source?.label
            color(this, raised, cream)
        }

        val step = Dost.lines.lastOrNull()?.takeIf { it.kind == "step" && Dost.state == "thinking" }
        val state = when (Dost.state) {
            "thinking" -> step?.text ?: "Working on it"
            "speaking" -> "Speaking"
            "asking" -> "Waiting for your answer"
            "paused" -> "Paused"
            "guiding" -> "Teaching you"
            else -> when {
                Dost.guard == Dost.Guard.ON -> "Checking this call for fraud"
                Dost.listening -> "Listening"
                Dost.closedBy == Dost.Why.CALL -> "In a call. Tap the microphone to talk"
                Dost.closedBy == Dost.Why.OTHER_APP -> "Another app uses the microphone"
                Dost.muted -> "Microphone off"
                else -> "Ready"
            }
        }
        // The waves show these two. Only news needs words, as on the desktop.
        val plain = Dost.live.isEmpty() && (state == "Listening" || state == "Speaking")
        find<TextView>(R.id.caption).apply {
            text = if (plain) "" else Dost.live.ifEmpty { state }
            contentDescription = if (plain) state else null
        }
        find<WaveView>(R.id.wave).show(look, Dost.state, Dost.listening)
        // The screen of the phone stays on while Dost works or waits for an answer.
        keepScreenOn = Dost.state != "idle"
        // Orange only while the microphone is open. See docs/PRIVACY.md.
        find<ImageButton>(R.id.talk).apply {
            setImageResource(if (Dost.listening || !Dost.muted && Dost.closedBy == null) R.drawable.talk else R.drawable.talk_off)
            contentDescription = context.getString(if (Dost.listening) R.string.mute else R.string.talk)
            if (Dost.listening) color(this, context.getColor(R.color.saffron), 0xFF141414.toInt()) else color(this, Color.TRANSPARENT, cream)
        }
        if (Dost.listening != heard) {
            heard = Dost.listening
            if (heard) find<View>(R.id.talk).apply {
                scaleX = .7f
                scaleY = .7f
                animate().scaleX(1f).scaleY(1f).setDuration(420).setInterpolator(OvershootInterpolator())
            }
        }
        // The panel over other apps and the one in the app follow the same Dost, and only the one in view is felt.
        if (inApp == MainActivity.visible) Feel.follow(this)
        color(find(R.id.close), Color.TRANSPARENT, cream)
    }

    companion object {
        /** The width of the small panel in dp: 260 of the pages, drawn at the size of a phone. */
        const val SMALL = 150
        private const val CALM_FOR = 6000L
    }
}

/** Long words scroll, and the app under the panel stays in view. */
class LowScroll(context: Context, attributes: AttributeSet?) : ScrollView(context, attributes) {
    /** The part of the screen that it takes at most. */
    var share = .28

    override fun onMeasure(width: Int, height: Int) =
        super.onMeasure(width, MeasureSpec.makeMeasureSpec((resources.displayMetrics.heightPixels * share).toInt(), MeasureSpec.AT_MOST))
}
