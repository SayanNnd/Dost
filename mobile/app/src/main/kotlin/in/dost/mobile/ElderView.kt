package `in`.dost.mobile

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Color
import android.util.TypedValue
import android.view.View
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/**
 * The panel of elder mode: one large button to talk, large words, and labels in the language of the user. PanelView shows it in place of
 * the bird on its branch. It has the same rules as the other panel, and only fewer things at once.
 */
@SuppressLint("ViewConstructor")
class ElderView(context: Context) : ScrollView(context) {
    init {
        Words.load(context)
        inflate(context, R.layout.elder, this)
        isVerticalScrollBarEnabled = false
        find<LowScroll>(R.id.elder_scroll).apply {
            share = .34
            isNestedScrollingEnabled = true // It scrolls inside this one.
        }
        press(R.id.elder_yes) { if (Dost.question == null && Dost.lesson != null) Dost.stopAll() else Dost.press("yes") }
        press(R.id.elder_no) { Dost.press("no") }
        press(R.id.elder_talk) { Talk.toggle(context) }
        press(R.id.elder_again) { Dost.again() }
        press(R.id.elder_slower) { Dost.again(slow = true) }
        press(R.id.elder_fraud) { Dost.submit(Words.of("Is this a fraud?")) }
        press(R.id.elder_family) { runCatching { Hands.dialler(context, Dost.trusted.second) } } // A tablet has no dialler.
        press(R.id.elder_police) { runCatching { Hands.dialler(context, "1930") } }
        press(R.id.elder_home) { Talk.home(context) }
        press(R.id.elder_end) { Talk.end(context) }
    }

    /** "Very large letters" of the setup. The letter size of Android counts on top of it. */
    private val larger get() = if (Dost.choice.optString("size") == "large") 1.25f else 1f

    /** Large letters need the whole width for each button. */
    private val narrow get() = resources.configuration.run { fontScale * larger > 1.2f || screenWidthDp < 340 }

    /** At the largest letters of Android the buttons need more room than a small phone has. Then this scrolls, and the app in front stays in view a little. */
    override fun onMeasure(width: Int, height: Int) {
        val most = (resources.displayMetrics.heightPixels * .88).toInt()
        val room = if (MeasureSpec.getMode(height) == MeasureSpec.UNSPECIFIED) most else minOf(most, MeasureSpec.getSize(height))
        super.onMeasure(width, MeasureSpec.makeMeasureSpec(room, MeasureSpec.AT_MOST))
    }

    private fun dp(size: Int) = (size * resources.displayMetrics.density).toInt()

    private fun <T : View> find(id: Int): T = findViewById(id)

    private fun press(id: Int, work: () -> Unit) = find<View>(id).setOnClickListener {
        Feel.play(it, "tap")
        work()
    }

    /** One long word can be wider than the phone at the largest letters. It gets smaller and never breaks in the middle. */
    private fun TextView.fit(sp: Float, sides: Int) {
        setTextSize(TypedValue.COMPLEX_UNIT_SP, sp * larger)
        val wide = resources.displayMetrics.widthPixels
        val room = if (this in halves && !narrow) (wide - dp(44)) / 2 - dp(26) else wide - dp(sides)
        val long = text.split(' ').maxOf { paint.measureText(it) }
        if (long > room) setTextSize(TypedValue.COMPLEX_UNIT_PX, textSize * room / long)
    }

    private fun button(id: Int, words: String?, face: Int? = null, letters: Int = Color.WHITE, sign: String = "") = find<Button>(id).apply {
        visibility = if (words == null) GONE else VISIBLE
        text = sign + words.orEmpty()
        contentDescription = words
        if (face != null) backgroundTintList = ColorStateList.valueOf(face)
        setTextColor(letters)
        compoundDrawableTintList = ColorStateList.valueOf(letters)
        fit(if (id == R.id.elder_talk) 26f else 22f, if (compoundDrawablesRelative[0] == null) 88 else 128) // The handset takes room too.
    }

    private fun write(id: Int, words: String, color: Int) = find<TextView>(id).apply {
        text = words
        setTextColor(color)
        if (id == R.id.elder_state) fit(22f, 132) else setTextSize(TypedValue.COMPLEX_UNIT_SP, 24f * larger)
    }

    /** A new letter size of the settings counts at once, so this is not only for the start. */
    private fun stack() {
        if (narrow) for (row in listOf(R.id.elder_row, R.id.elder_last)) find<LinearLayout>(row).apply {
            if (orientation == LinearLayout.VERTICAL) return@apply
            orientation = LinearLayout.VERTICAL
            for (i in 0 until childCount) getChildAt(i).layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { if (i > 0) topMargin = dp(12) }
        }
    }

    fun draw() {
        stack()
        val look = Birds.look(Dost.choice)
        val (cream, raised) = context.getColor(R.color.cream) to context.getColor(R.color.raised)
        find<BirdView>(R.id.elder_bird).show(look, Dost.state, Dost.listening)

        // The words stay as long as the panel. A person who did not hear the answer can read it.
        val last = Dost.lines.lastOrNull { it.kind == "dost" || it.kind == "error" }.takeIf { Dost.lines.lastOrNull()?.kind != "user" && (!Dost.busy || Dost.listening || Dost.state == "speaking") }
        val answer = Dost.lines.lastOrNull { it.kind == "dost" }?.text
        val told = if (last?.kind == "error" && last.text.startsWith("No sound:")) answer ?: last.text else last?.text
        val lesson = Dost.lesson
        val words = Dost.question ?: lesson?.getString("say") ?: Dost.paused ?: told
        val asks = Dost.question != null || lesson != null || Dost.paused != null
        find<View>(R.id.elder_scroll).visibility = if (words.isNullOrEmpty()) GONE else VISIBLE
        write(R.id.elder_words, words.orEmpty(), if (!asks && last?.kind == "error" && told == last.text) context.getColor(R.color.alarm) else cream)

        val state = when (Dost.state) {
            "thinking" -> "Working on it"
            "speaking" -> "Speaking"
            "asking" -> "Waiting for your answer"
            "paused" -> "Paused"
            "guiding" -> "Teaching you"
            else -> ""
        }
        write(R.id.elder_state, Dost.live.ifEmpty { if (state.isEmpty()) "" else Words.of(state) }, cream)

        val (name, number) = Dost.trusted
        val known = name.isNotEmpty() && number.isNotEmpty()
        // Yes is round, green and above. No has corners, a frame and its place below. Nobody needs the colour or the words to know which is which.
        val (yes, no) = when {
            Dost.question != null -> Dost.buttons
            lesson != null -> "Stop the lesson" to null
            Dost.paused != null -> "Continue" to "Stop"
            else -> null to null
        }
        val agree = if (yes == "Call my family" && known) Words.of("Call {name}", name) else yes?.let { Words.of(it) }
        button(R.id.elder_yes, agree, if (lesson != null && Dost.question == null) raised else GREEN, sign = if (no == null || yes == "Call my family") "" else "✓  ")
        button(R.id.elder_no, no?.let(Words::of), letters = cream, sign = if (no == "Later") "" else "✕  ") // "Later" is no refusal.

        val closed = when (Dost.closedBy) {
            Dost.Why.CALL -> "In a call"
            Dost.Why.OTHER_APP -> "Another app uses the microphone"
            else -> "Tap and talk"
        }
        // Orange only while the microphone is open. See docs/PRIVACY.md.
        if (Dost.listening) button(R.id.elder_talk, Words.of("Listening"), context.getColor(R.color.saffron), 0xFF141414.toInt())
        else button(R.id.elder_talk, Words.of(closed), look.accent, look.onAccent)
        val repeats = Dost.question != null || !asks && answer != null && Dost.state != "thinking"
        button(R.id.elder_again, Words.of("Say it again").takeIf { repeats }, raised, cream)
        button(R.id.elder_slower, Words.of("Slower").takeIf { repeats }, raised, cream)
        find<View>(R.id.elder_row).visibility = if (repeats) VISIBLE else GONE
        // These two open the dialler, and the user calls. Dost calls nobody.
        val family = when {
            // Before a risky step. The question stays open.
            known && Dost.question != null && Dost.buttons.first == PERMISSION -> Words.of("Ask {name} first", name)
            !Dost.help -> null
            known -> Words.of("Call {name}", name)
            else -> Words.of("Call my family")
        }
        button(R.id.elder_family, family, raised, cream)
        button(R.id.elder_police, Words.of("Call 1930").takeIf { Dost.help }, raised, cream)
        // Dost looks only after this button or the same question by voice, and only at the app that is under the panel.
        button(R.id.elder_fraud, Words.of("Is this a fraud?").takeIf { !asks && !Dost.help && Dost.state == "idle" && !MainActivity.visible }, raised, cream)
        // While a question is open, its No stops the step. These two stay out of its way.
        button(R.id.elder_home, Words.of("Go home").takeIf { Dost.question == null && !MainActivity.visible }, letters = cream)
        button(R.id.elder_end, Words.of(if (Dost.busy) "Stop" else "Close").takeIf { Dost.question == null }, letters = cream)
        find<View>(R.id.elder_last).visibility = if (Dost.question == null) VISIBLE else GONE
    }

    private val halves by lazy { listOf(R.id.elder_again, R.id.elder_slower, R.id.elder_home, R.id.elder_end).map { find<TextView>(it) } }

    private companion object {
        const val GREEN = 0xFF2F9560.toInt()
        /** The yes of a question for permission: `YES_NO` in crates/core/src/agent/session.rs. */
        const val PERMISSION = "Yes, do it"
    }
}
