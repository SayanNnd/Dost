package `in`.dost.mobile

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.provider.Settings
import android.text.format.DateUtils
import android.view.View
import android.view.WindowInsets
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/** Android draws the screens of apps under its own bars and the keyboard. This keeps the contents away from them. */
fun View.keepInside(pad: Int) = setOnApplyWindowInsetsListener { view, all ->
    val bars = all.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime())
    view.setPadding(bars.left + pad, bars.top + pad, bars.right + pad, bars.bottom + pad)
    all
}

/** Draws the state of Dost, in its own app and in the panel over other apps. */
@SuppressLint("ViewConstructor")
class DostView(context: Context, private val overOthers: Boolean) : LinearLayout(context) {
    private val watch: () -> Unit = ::draw
    private val pad = (16 * resources.displayMetrics.density).toInt()

    init {
        orientation = VERTICAL
        if (overOthers) setPadding(pad, pad, pad, pad) else keepInside(pad)
        inflate(context, R.layout.dost, this)
        find<View>(R.id.talk).setOnClickListener { Talk.toggle(context) }
        find<View>(R.id.yes).setOnClickListener { Dost.press("yes") }
        find<View>(R.id.no).setOnClickListener { Dost.press("no") }
        find<View>(R.id.hands_off).setOnClickListener { context.startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) }
        val corner = find<ImageButton>(R.id.corner)
        val typed = find<EditText>(R.id.typed)
        if (overOthers) {
            setBackgroundResource(R.drawable.panel)
            find<ScrollView>(R.id.scroll).layoutParams = LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT)
            find<View>(R.id.welcome).visibility = GONE
            typed.visibility = GONE // The panel never takes the keyboard from the other app.
            corner.setImageResource(R.drawable.close)
            corner.contentDescription = context.getString(R.string.close)
            corner.setOnClickListener { Talk.end(context) }
        } else {
            corner.setImageResource(R.drawable.sliders)
            corner.contentDescription = context.getString(R.string.settings)
            corner.setOnClickListener { context.startActivity(Intent(context, SettingsActivity::class.java)) }
            typed.setOnEditorActionListener { _, action, _ ->
                val text = typed.text.toString().trim()
                if (action == EditorInfo.IME_ACTION_SEND && text.isNotEmpty()) {
                    typed.text.clear()
                    Talk.submit(context, text)
                }
                true
            }
        }
    }

    private fun <T : View> find(id: Int): T = findViewById(id)

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        Dost.watchers += watch
        draw()
    }

    override fun onDetachedFromWindow() {
        Dost.watchers -= watch
        super.onDetachedFromWindow()
    }

    private fun line(text: String, color: Int, size: Float) = TextView(context).apply {
        this.text = text
        textSize = size
        setTextColor(context.getColor(color))
        setPadding(0, 0, 0, pad / 2)
        setTextIsSelectable(!overOthers)
    }

    private fun draw() {
        val log = find<LinearLayout>(R.id.log)
        log.removeAllViews()
        // Over another app there is room only for the newest.
        val lines = if (overOthers) Dost.lines.takeLast(2) else Dost.lines
        for (line in lines) {
            log.addView(
                when (line.kind) {
                    "user" -> line("“${line.text}”", R.color.soft, 16f)
                    "dost" -> line(line.text, R.color.ink, 18f)
                    "error" -> line(line.text, R.color.alarm, 15f)
                    else -> when (line.state) {
                        "done" -> line("✓ ${line.text}", R.color.soft, 14f)
                        "failed", "refused" -> line("✕ ${line.text}", R.color.alarm, 14f)
                        else -> line("… ${line.text}", R.color.soft, 14f)
                    }
                }.apply { if (overOthers) maxLines = 3 },
            )
        }
        find<View>(R.id.ask).visibility = if (Dost.question == null) GONE else VISIBLE
        find<TextView>(R.id.question).text = Dost.question
        Dost.buttons?.let { (yes, no) ->
            find<TextView>(R.id.yes).text = yes
            find<TextView>(R.id.no).text = no
        }
        find<TextView>(R.id.live).apply {
            text = Dost.live
            visibility = if (Dost.live.isEmpty()) GONE else VISIBLE
        }
        // The open microphone comes first, also while Dost asks something.
        find<TextView>(R.id.status).text = if (Dost.listening) "Listening" else when (Dost.state) {
            "thinking" -> "Working on it"
            "speaking" -> "Speaking"
            "asking" -> "Waiting for your answer"
            else -> "Ready"
        }
        find<BirdView>(R.id.talk).apply {
            bird = Dost.mascot
            show(Dost.listening, Dost.state)
        }
        find<TextView>(R.id.name).text = Birds.all(context)[Dost.mascot]?.name
        if (!overOthers) {
            find<View>(R.id.welcome).visibility = if (lines.isEmpty()) VISIBLE else GONE
            find<View>(R.id.hands_off).visibility = if (HandsService.now == null) VISIBLE else GONE
            drawLater()
            find<ScrollView>(R.id.scroll).let { it.post { it.fullScroll(FOCUS_DOWN) } }
        }
    }

    private fun drawLater() {
        val list = find<LinearLayout>(R.id.later)
        list.removeAllViews()
        list.visibility = if (Dost.later.length() == 0) GONE else VISIBLE
        if (Dost.later.length() == 0) return
        list.addView(line(context.getString(R.string.later), R.color.soft, 14f))
        for (i in 0 until Dost.later.length()) {
            val task = Dost.later.getJSONObject(i)
            val at = DateUtils.formatDateTime(context, task.getLong("at"), DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_WEEKDAY or DateUtils.FORMAT_SHOW_TIME or DateUtils.FORMAT_ABBREV_ALL)
            val repeat = task.optString("repeat", "none").let { if (it == "none") "" else " ($it)" }
            val row = LinearLayout(context)
            row.addView(line("$at$repeat: ${task.getString("task")}", R.color.ink, 15f), LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
            row.addView(line(context.getString(R.string.remove), R.color.soft, 15f).apply {
                setTextIsSelectable(false)
                minHeight = pad * 3
                setPadding(pad, 0, 0, 0)
                setOnClickListener { Dost.removeLater(task.getString("id")) }
            })
            list.addView(row)
        }
    }
}
