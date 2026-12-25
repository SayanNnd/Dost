package `in`.dost.mobile

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.os.SystemClock
import android.util.AttributeSet
import android.view.View
import kotlin.math.roundToInt
import org.json.JSONArray
import org.json.JSONObject

// The drawing of ui/bird.js, which draws the same birds on the computer. A change there belongs here too.
private val INK = rgb("#1b1f3b")
private val CREAM = rgb("#fffaf0")
private const val WIDTH = 30
private const val HEIGHT = 32
private const val GROUND = 25
private val BRANCH = listOf(
    "......................nn......",
    ".nn...................Nnn.....",
    ".nnN.................xNN......",
    "..NxLLLLLLLLLLLLLLLLLLx.......",
    "LLLxxxxxxLxxxxxxxxxxxxxLLL....",
    "xxxxxDxxxxxxxxxDxxxxxxxxxxLL..",
    "DDDDDDDDDxxxDDDDDDDxxDDDDDDD..",
    ".........DDN........nD........",
    "..........nn........nn........",
    "..........nN..................",
)
private val FEET = listOf("..........lll.lll")
// Low, middle and high.
private val CREST = listOf(
    listOf(".kk.kk..", "kHHkHHkk"),
    listOf("kk.kk...", "kHkHHkk.", ".kHHHHHk"),
    listOf("kkk.....", "kHHkkk..", ".kHHHHkk", "..kHHHHk"),
)
// The peacock always wears its crown. It grows too.
private val CROWN = listOf(
    listOf("T.T.T", ".k.k.", ".kkk."),
    listOf("T.T.T", "k.k.k", ".kkk.", "..k.."),
    listOf("T.T.T", "k.k.k", "k.k.k", ".kkk.", "..k.."),
)
private val EYE = mapOf(2 to listOf("kF", "kk", "kk"), 3 to listOf("kkF", "kkk", "kkk"))
private val SHUT = mapOf(2 to listOf("..", "..", "kk"), 3 to listOf("...", "...", "kkk"))
private val TALK = intArrayOf(1, 2, 0, 1, 0, 0)
private val THINK = intArrayOf(0, 0, 0, 1, 1, 1, 0, 0, 0, -1, -1, -1)
private val WOOD = pens('l' to rgb("#8a5230"), 'x' to rgb("#7a4a2b"), 'D' to rgb("#56311c"), 'L' to rgb("#9a6238"), 'n' to rgb("#4fae5a"), 'N' to rgb("#2f7f44"))

private fun rgb(hex: String) = Color.parseColor(hex)

/** A colour for each letter. 0 is no pixel. */
private fun pens(vararg colors: Pair<Char, Int>) = IntArray(128).also { pens -> for ((letter, color) in colors) pens[letter.code] = color }

private fun mix(a: Int, b: Int, share: Double): Int {
    fun part(shift: Int) = (a shr shift and 255).let { (it + ((b shr shift and 255) - it) * share).roundToInt() }
    return Color.rgb(part(16), part(8), part(0))
}

private fun lines(list: JSONArray) = List(list.length()) { list.getString(it) }

/** Lines of pixels, and the line where they start. */
class Part(json: JSONObject) {
    val y = json.getInt("y")
    val rows = lines(json.getJSONArray("rows"))
}

/** One bird of ui/birds.js. */
class Bird(json: JSONObject) {
    val name: String = json.getString("name")
    val about: String = json.getString("about")
    val back = json.optJSONObject("back")?.let(::Part)
    val body = Part(json.getJSONObject("body"))
    val head = Part(json.getJSONObject("head"))
    /** The neck gets longer when the head goes up. */
    val neck = listOf(head.rows.last())
    val eyes = json.getJSONArray("eyes").let { all -> List(all.length()) { all.getJSONArray(it).let { eye -> eye.getInt(0) to eye.getInt(1) } } }
    val eye = json.getInt("eye")
    private val beak = json.getJSONObject("beak")
    val beakX = beak.getInt("x")
    val beakY = beak.getInt("y")
    val shut = lines(beak.getJSONArray("shut"))
    val open = lines(beak.getJSONArray("open"))
    /** The beak at its widest: one more line of the mouth. */
    val wide = open.indexOfLast { 'm' in it }.let { at -> open.take(at) + open[at] + open.drop(at) }
    val crown = json.opt("crest") == "crown"
    /** Where the crest stands up, or null for a bird without one. */
    val crest = json.optJSONArray("crest")?.let { it.getInt(0) to it.getInt(1) }
    val pens = json.getJSONObject("colors").let { all ->
        val (head, wing, chest, beak) = listOf("head", "wing", "chest", "beak").map { rgb(all.getString(it)) }
        pens(
            'H' to head, 'h' to mix(head, INK, 0.35), 'i' to mix(head, CREAM, 0.3), 'W' to wing, 'w' to mix(wing, CREAM, 0.4), 'v' to mix(wing, INK, 0.35),
            'C' to chest, 'c' to mix(chest, rgb("#be5a14"), 0.35), 'l' to mix(chest, CREAM, 0.35), 'B' to beak, 'b' to mix(beak, INK, 0.3),
            'F' to rgb(all.getString("face")), 'T' to rgb(all.getString("extra")), 'k' to INK, 'm' to rgb("#8f2f14"), 'j' to WOOD['l'.code],
        )
    }
}

object Birds {
    private var all: Map<String, Bird>? = null

    /** The birds by their ids, in the order of the computer. The build copies ui/birds.js into the app. */
    fun all(context: Context) = all ?: read(context.assets.open("birds.js").use { String(it.readBytes()) }).also { all = it }

    /** The object in the file is JSON for the lenient reader of Android, apart from its trailing commas. */
    fun read(script: String): Map<String, Bird> {
        val birds = JSONObject(script.substringAfter("BIRDS =").substringBeforeLast(';').replace(Regex(""",(\s*[}\]])"""), "$1"))
        return birds.keys().asSequence().associateWith { Bird(birds.getJSONObject(it)) }
    }
}

/** Draws a bird on its branch as ui/bird.js does. The beak moves when Dost speaks, and the crest stands up while it listens. */
class BirdView(context: Context, attributes: AttributeSet?) : View(context, attributes) {
    private val pen = Paint()
    private var listening = false
    private var state = "idle"

    /** The id of the bird in ui/birds.js. */
    var bird = "bulbul"
        set(value) {
            field = value
            invalidate()
        }

    fun show(listening: Boolean, state: String) {
        this.listening = listening
        this.state = state
        isSelected = listening
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        val look = Birds.all(context).let { it[bird] ?: it.getValue("bulbul") }
        val unit = maxOf(1, minOf(width / WIDTH, height / HEIGHT))
        val left = (width - unit * WIDTH) / 2
        val top = (height - unit * HEIGHT) / 2
        fun rows(lines: List<String>, x: Int, y: Int, pens: IntArray = look.pens) {
            for ((j, line) in lines.withIndex()) for ((i, letter) in line.withIndex()) {
                val color = if (letter.code < pens.size) pens[letter.code] else 0
                if (color == 0) continue
                pen.color = color
                val l = (left + (x + i) * unit).toFloat()
                val t = (top + (y + j) * unit).toFloat()
                canvas.drawRect(l, t, l + unit, t + unit, pen)
            }
        }

        val move = ValueAnimator.areAnimatorsEnabled() // Off when the user removes animations.
        val tick = (SystemClock.uptimeMillis() / 120).toInt()
        val talking = state == "speaking"
        val mouth = if (!talking) 0 else if (move) TALK[tick % TALK.size] else 1
        val level = if (listening) Dost.mic.level else 0f
        val shut = state == "paused" || (move && tick % 34 == 0)
        var dx = 0
        var dy = 0
        if (move && talking) {
            // The head goes up with a loud word, and turns a little to the listener now and then.
            dy = if (mouth == 2) -1 else 0
            dx = if (mouth != 0 && tick % 20 > 11) 1 else 0
        }
        if (move && state == "thinking") dx = THINK[tick % THINK.size]
        if (state == "asking") dy = if (move && tick % 16 < 8) -1 else 0
        if (state == "paused") dy = 1
        if (move && state == "idle" && !listening) dy = if (tick % 24 < 12) 0 else 1
        // A bird without a crest lifts its head to the voice of the user.
        if (listening && look.crest == null && !look.crown) dy = if (level > 0.35f) -1 else 0

        look.back?.let { rows(it.rows, 0, it.y) }
        rows(BRANCH, 0, GROUND - 3, WOOD)
        rows(look.body.rows, 0, look.body.y)
        rows(FEET, 1, GROUND, WOOD)
        val head = look.head
        if (dy < 0) rows(look.neck, dx, head.y + head.rows.size - 1)
        val high = if (listening) 1 + (level * 2).roundToInt() else if (state == "asking" || mouth == 2) 1 else 0
        if (look.crown) {
            val lines = CROWN[maxOf(0, high - 1)]
            rows(lines, 17 + dx, head.y + dy - lines.size + 1)
        } else if (look.crest != null && high > 0) {
            val lines = CREST[high - 1]
            rows(lines, look.crest.first + dx, look.crest.second + dy - lines.size + 1)
        }
        rows(head.rows, dx, head.y + dy)
        val glance = if (state == "thinking") dx else 0
        for ((x, y) in look.eyes) rows((if (shut) SHUT else EYE).getValue(look.eye), x + dx + glance, y + dy)
        rows(if (mouth == 2) look.wide else if (mouth == 1) look.open else look.shut, look.beakX + dx, look.beakY + dy)
        if (move && isAttachedToWindow) postInvalidateDelayed(120)
    }
}
