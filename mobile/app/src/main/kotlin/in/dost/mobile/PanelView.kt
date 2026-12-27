package `in`.dost.mobile

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Color
import android.net.Uri
import android.util.AttributeSet
import android.view.View
import android.view.animation.OvershootInterpolator
import android.widget.Button
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/** The bird on its branch, with what Dost says and asks. The same one is over other apps and in the app of Dost. */
@SuppressLint("ViewConstructor")
class PanelView(context: Context, private val inApp: Boolean) : LinearLayout(context) {
    private val watch: () -> Unit = ::draw

    init {
        orientation = VERTICAL
        Birds.load(context)
        inflate(context, R.layout.panel, this)
        press(R.id.talk) { Talk.toggle(context) }
        press(R.id.close) { Talk.end(context) }
        press(R.id.yes) { if (Dost.question == null && Dost.lesson != null) Dost.stopAll() else Dost.press("yes") }
        press(R.id.no) { Dost.press("no") }
        press(R.id.source) {
            val url = Uri.parse(Dost.source?.url ?: return@press)
            if (url.scheme == "https" || url.scheme == "http") runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, url).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
        }
        press(R.id.caption) { context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
    }

    private fun <T : View> find(id: Int): T = findViewById(id)

    private fun press(id: Int, work: () -> Unit) = find<View>(id).setOnClickListener {
        Feel.play(it, "tap")
        work()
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

    private fun draw() {
        val look = Birds.look(Dost.choice)
        val (cream, raised) = context.getColor(R.color.cream) to context.getColor(R.color.raised)
        find<BirdView>(R.id.bird).show(look, Dost.state, Dost.listening)

        // One question at a time: for permission, for a lesson, or after a pause. Without one, the last answer.
        val last = Dost.lines.lastOrNull { it.kind == "dost" || it.kind == "error" }.takeIf { Dost.lines.lastOrNull()?.kind != "user" && (Dost.state == "speaking" || !Dost.busy || Dost.listening) }
        val lesson = Dost.lesson
        val words = Dost.question ?: lesson?.getString("say") ?: Dost.paused ?: last?.text
        val asks = Dost.question != null || lesson != null || Dost.paused != null
        arrive(words)
        shown(R.id.bubble, !words.isNullOrEmpty())
        find<TextView>(R.id.words).apply {
            text = words
            setTextColor(if (!asks && last?.kind == "error") context.getColor(R.color.alarm) else cream)
        }
        shown(R.id.title, Dost.question == null && lesson != null)
        find<TextView>(R.id.title).text = lesson?.let { "Step ${it.getInt("step")} of ${it.getInt("steps")}" }
        shown(R.id.buttons, asks)
        shown(R.id.no, Dost.question != null || lesson == null)
        val (yes, no) = when {
            Dost.question != null -> Dost.buttons
            lesson != null -> context.getString(R.string.end_lesson) to ""
            else -> context.getString(R.string.go_on) to context.getString(R.string.end_task)
        }
        find<Button>(R.id.yes).apply {
            text = yes
            // A yes to a question is always green, whatever colour the bird has.
            when {
                Dost.question != null -> color(this, 0xFF2F9560.toInt(), Color.WHITE)
                lesson != null -> color(this, raised, cream)
                else -> color(this, look.accent, look.onAccent)
            }
        }
        find<Button>(R.id.no).apply {
            text = no
            color(this, raised, cream)
        }
        shown(R.id.source, !asks && last?.kind == "dost" && Dost.source != null)
        find<Button>(R.id.source).apply {
            text = Dost.source?.label
            color(this, raised, cream)
        }

        find<TextView>(R.id.caption).text = Dost.live.ifEmpty {
            val step = Dost.lines.lastOrNull()?.takeIf { it.kind == "step" && Dost.state == "thinking" }
            step?.text ?: when (Dost.state) {
                "thinking" -> "Working on it"
                "speaking" -> "Speaking"
                "asking" -> "Waiting for your answer"
                "paused" -> "Paused"
                "guiding" -> "Teaching you"
                else -> if (Dost.listening) "Listening" else "Ready"
            }
        }
        // Orange only while the microphone is open. See docs/PRIVACY.md.
        if (Dost.listening) color(find(R.id.talk), context.getColor(R.color.saffron), 0xFF141414.toInt())
        else color(find(R.id.talk), Color.TRANSPARENT, cream)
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
}

/** Long words scroll, and the app under the panel stays in view. */
class LowScroll(context: Context, attributes: AttributeSet?) : ScrollView(context, attributes) {
    override fun onMeasure(width: Int, height: Int) =
        super.onMeasure(width, MeasureSpec.makeMeasureSpec((resources.displayMetrics.heightPixels * .28).toInt(), MeasureSpec.AT_MOST))
}
