package `in`.dost.mobile

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.util.AttributeSet
import android.view.View
import org.json.JSONArray
import org.json.JSONObject

/** The birds of ui/birds.js. The pages and the panel have the same pictures, and only that file has them. */
object Birds {
    private lateinit var all: JSONObject

    fun load(context: Context) {
        if (::all.isInitialized) return
        val file = context.assets.open("ui/birds.js").bufferedReader().readText()
        // The table is nearly JSON, and this parser takes its short quotes and plain names. It does not take a comma before the end.
        all = JSONObject(file.substring(file.indexOf('{', file.indexOf("export const BIRDS"))).substringBeforeLast(';').replace(Regex(",(\\s*[}\\]])"), "$1"))
    }

    class Look(val bird: JSONObject, val colors: Map<Char, Int>, val accent: Int, val onAccent: Int)

    private fun mix(a: Int, b: Int, share: Double): Int {
        fun part(of: (Int) -> Int) = (of(a) + (of(b) - of(a)) * share).toInt()
        return Color.rgb(part(Color::red), part(Color::green), part(Color::blue))
    }

    private const val INK = 0xFF1B1F3B.toInt()
    private const val CREAM = 0xFFFFFAF0.toInt()

    /** The same as looks(), paint() and tint() in ui/bird.js. */
    fun look(choice: JSONObject): Look {
        val own = choice.optJSONObject("custom")?.takeIf { choice.optString("id") == "custom" }
        val bird = all.optJSONObject(own?.optString("bird") ?: choice.optString("id")) ?: all.getJSONObject("bulbul")
        val given = bird.getJSONObject("colors")
        fun color(name: String): Int {
            val mine = own?.optString(name).orEmpty()
            return Color.parseColor(if (name in OWN && COLOR.matches(mine)) mine else given.getString(name))
        }
        val (head, wing, chest) = Triple(color("head"), color("wing"), color("chest"))
        val beak = color("beak")
        val colors = mapOf(
            'H' to head, 'h' to mix(head, INK, .35), 'i' to mix(head, CREAM, .3), 'W' to wing, 'w' to mix(wing, CREAM, .4), 'v' to mix(wing, INK, .35),
            'C' to chest, 'c' to mix(chest, 0xFFBE5A14.toInt(), .35), 'l' to mix(chest, CREAM, .35), 'B' to beak, 'b' to mix(beak, INK, .3), 'F' to color("face"), 'T' to color("extra"),
            'k' to INK, 'm' to 0xFF8F2F14.toInt(), 'j' to 0xFF8A5230.toInt(),
        )
        val accent = bird.optJSONArray("pages")?.takeIf { own == null }?.let { Color.parseColor(it.getString(0)) } ?: head
        return Look(bird, colors, accent, if (Color.luminance(accent) > 0.2) 0xFF141414.toInt() else Color.WHITE)
    }

    private val OWN = setOf("head", "wing", "chest", "beak")
    private val COLOR = Regex("#[0-9a-fA-F]{6}")
}

/** The bird of the panel. It shows what Dost does: ui/bird.js draws the same one, with some more moves. */
class BirdView(context: Context, attributes: AttributeSet?) : View(context, attributes) {
    private val paint = Paint()
    private var look: Birds.Look? = null
    private var state = "idle"
    private var open = false
    /** Looks to the left. */
    var turned = false
        set(on) {
            field = on
            invalidate()
        }
    private val began = System.currentTimeMillis()
    private val again = Runnable(::invalidate)

    fun show(look: Birds.Look, state: String, open: Boolean) {
        this.look = look
        this.state = if (state == "guiding") "asking" else state
        this.open = open
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        val look = look ?: return
        if (turned) canvas.scale(-1f, 1f, width / 2f, 0f)
        val unit = width / WIDTH.toFloat()
        val bird = look.bird
        val tick = ((System.currentTimeMillis() - began) / 120).toInt()
        fun rows(lines: List<String>, x: Int, y: Int, colors: Map<Char, Int> = look.colors) = lines.forEachIndexed { j, line ->
            line.forEachIndexed { i, letter ->
                paint.color = colors[letter] ?: return@forEachIndexed
                // A little wider than its place, so that no line shows between two of them.
                canvas.drawRect((x + i) * unit, (y + j) * unit, (x + i + 1) * unit + .5f, (y + j + 1) * unit + .5f, paint)
            }
        }
        val mouth = if (state == "speaking") MOUTH[tick % MOUTH.size] else 0
        var (dx, dy) = 0 to 0
        when {
            state == "speaking" -> {
                dy = if (mouth == 2) -1 else 0
                dx = if (mouth > 0 && tick % 20 > 11) 1 else 0
            }
            state == "thinking" -> dx = THINKS[tick % THINKS.size]
            state == "asking" -> dy = if (tick % 16 < 8) -1 else 0
            state == "paused" -> dy = 1
            open -> dy = if (bird.isNull("crest") && Dost.mic.level > .35f) -1 else 0
            else -> dy = if (tick % 24 < 12) 0 else 1
        }
        bird.optJSONObject("back")?.let { rows(it.lines("rows"), 0, it.getInt("y")) }
        val (body, head, beak) = Triple(bird.getJSONObject("body"), bird.getJSONObject("head"), bird.getJSONObject("beak"))
        rows(body.lines("rows"), 0, body.getInt("y"))
        rows(FEET, 1, GROUND)
        val face = head.lines("rows")
        val top = head.getInt("y")
        if (dy < 0) rows(face.takeLast(1), dx, top + face.size - 1) // The neck gets longer.
        val high = if (open) 1 + Math.round(Dost.mic.level * 2) else if (state == "asking" || mouth == 2) 1 else 0
        when (val crest = bird.opt("crest")) {
            "crown" -> CROWN[maxOf(0, high - 1)].let { rows(it, 17 + dx, top + dy - it.size + 1) }
            "tuft" -> TUFT[maxOf(0, high - 1)].let { rows(it, 9 + dx, top + dy - it.size + 2) }
            is JSONArray -> if (high > 0) CREST[high - 1].let { rows(it, crest.getInt(0) + dx, crest.getInt(1) + dy - it.size + 1) }
        }
        rows(face, dx, top + dy)
        val (eyes, wide) = bird.getJSONArray("eyes") to (bird.getInt("eye") == 3)
        val shut = state == "paused" || tick % 34 == 0
        val eye = if (wide) (if (shut) listOf("...", "...", "kkk") else listOf("kkF", "kkk", "kkk")) else (if (shut) listOf("..", "..", "kk") else listOf("kF", "kk", "kk"))
        for (i in 0 until eyes.length()) eyes.getJSONArray(i).let { rows(eye, it.getInt(0) + dx + (if (state == "thinking") dx else 0), it.getInt(1) + dy) }
        var lines = beak.lines(if (mouth > 0) "open" else "shut")
        if (mouth == 2) lines.indexOfLast { 'm' in it }.let { lines = lines.take(it) + lines[it] + lines.drop(it) }
        rows(lines, beak.getInt("x") + dx, beak.getInt("y") + dy)
        if (isAttachedToWindow && android.animation.ValueAnimator.areAnimatorsEnabled()) {
            // One timer. Each change of the panel draws the bird too, and its own would come on top.
            removeCallbacks(again)
            postDelayed(again, if (state == "idle" && Dost.loud < Mic.QUIET) 240 else 60)
        }
    }

    private fun JSONObject.lines(key: String) = getJSONArray(key).let { all -> List(all.length()) { all.getString(it) } }

    private companion object {
        const val WIDTH = 30
        const val GROUND = 25
        val FEET = listOf("..........jjj.jjj")
        val MOUTH = listOf(1, 2, 0, 1, 0, 0)
        val THINKS = listOf(0, 0, 0, 1, 1, 1, 0, 0, 0, -1, -1, -1)
        // Low, middle and high.
        val CREST = listOf(listOf(".kk.kk..", "kHHkHHkk"), listOf("kk.kk...", "kHkHHkk.", ".kHHHHHk"), listOf("kkk.....", "kHHkkk..", ".kHHHHkk", "..kHHHHk"))
        val CROWN = listOf(listOf("T.T.T", ".k.k.", ".kkk."), listOf("T.T.T", "k.k.k", ".kkk.", "..k.."), listOf("T.T.T", "k.k.k", "k.k.k", ".kkk.", "..k.."))
        val TUFT = listOf(
            listOf(".kk.....", "kHHk....", ".kHHkk..", ".kHHHHk.", "..kHHHHk"),
            listOf("..kk....", ".kHHk...", ".kHHHk..", "..kHHHk.", "..kHHHHk"),
            listOf("...kk...", "..kHHk..", "..kHHk..", "..kHHHk.", "..kHHHk.", "..kHHHHk"),
        )
    }
}

/** The branch under the bird: branch() in ui/scene.js. */
class BranchView(context: Context, attributes: AttributeSet?) : View(context, attributes) {
    private val paint = Paint().apply { isFilterBitmap = false }
    private var picture: Bitmap? = null

    override fun onSizeChanged(width: Int, height: Int, oldWidth: Int, oldHeight: Int) {
        // One pixel of the branch is as large as one pixel of the bird, so a wide panel has a longer branch.
        if (width > 0 && height > 0) picture = draw(width * TALL / height)
    }

    override fun onDraw(canvas: Canvas) {
        picture?.let { canvas.drawBitmap(it, null, RectF(0f, 0f, width.toFloat(), height.toFloat()), paint) }
    }

    private fun draw(long: Int) = Bitmap.createBitmap(long, TALL, Bitmap.Config.ARGB_8888).also { picture ->
        val pen = Canvas(picture)
        fun dot(color: Long, x: Int, y: Int, w: Int = 1, h: Int = 1) {
            paint.color = color.toInt()
            pen.drawRect(x.toFloat(), y.toFloat(), (x + w).toFloat(), (y + h).toFloat(), paint)
        }
        for (x in 3 until long - 3) {
            val thick = minOf(4, 1 + minOf(x - 3, long - 4 - x) / 6)
            val y = 4 + Math.round(Math.sin(x / 17.0) * .6).toInt()
            dot(0xFF9A6238, x, y)
            dot(0xFF7A4A2B, x, y + 1, 1, thick - 1)
            dot(0xFF56311C, x, y + thick)
            if (x % 13 == 5) dot(0xFF56311C, x, y + 2, 3)
        }
        fun leaf(x: Int, y: Int, way: Int) {
            dot(0xFF4FAE5A, x, y, 3)
            dot(0xFF4FAE5A, x + way, y - 1, 3)
            dot(0xFF2F7F44, x + way, y + 1, 2)
            dot(0xFF2F7F44, x + 2 * way + 1, y - 2)
        }
        leaf(2, 4, -1)
        leaf(long - 18, 3, -1)
        leaf(long - 7, 4, 1)
        leaf(long - 12, 9, 1)
        var way = -1
        for (x in 14 until long - 24 step 46) {
            dot(0xFF7A4A2B, x, 8, 2, 2)
            leaf(x + 2 * way, 10, way)
            way = -way
        }
    }

    private companion object { const val TALL = 14 }
}
