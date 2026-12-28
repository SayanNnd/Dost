package `in`.dost.practice

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Intent
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.os.Bundle
import android.util.Log
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import kotlin.math.abs
import kotlin.math.hypot
import org.json.JSONObject

private fun tell(what: JSONObject) = Log.i("practice", what.toString())

/** A chess app that draws everything itself, so only a picture shows it. It allows each move: the test is the other side, and knows the rules. */
class ChessActivity : Activity() {
    private val pieces = HashMap<String, Char>()
    private var chosen: String? = null
    private var last = listOf<String>()
    private lateinit var board: View

    private fun square(row: Int, column: Int) = "${'a' + column}${8 - row}"

    private fun move(from: String, to: String) {
        val piece = pieces.remove(from) ?: return
        // A pawn that goes sideways to an empty square takes in passing. A king that goes two squares takes his rook along.
        if (piece in "Pp" && from[0] != to[0] && to !in pieces) pieces.remove("${to[0]}${from[1]}")
        if (piece in "Kk" && abs(from[0] - to[0]) == 2) {
            val (old, new) = if (to[0] == 'g') 'h' to 'f' else 'a' to 'd'
            pieces.remove("$old${to[1]}")?.let { pieces["$new${to[1]}"] = it }
        }
        pieces[to] = if (piece == 'P' && to[1] == '8') 'Q' else if (piece == 'p' && to[1] == '1') 'q' else piece
        last = listOf(from, to)
        board.invalidate()
    }

    private inner class Board : View(this) {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val side get() = width / 8f
        private val top get() = (height - width) / 2.6f

        override fun onDraw(canvas: Canvas) {
            canvas.drawColor(Color.rgb(48, 46, 43))
            for (row in 0..7) for (column in 0..7) {
                val name = square(row, column)
                val light = (row + column) % 2 == 0
                paint.style = Paint.Style.FILL
                paint.color = if (name == chosen || name in last) (if (light) Color.rgb(245, 246, 130) else Color.rgb(185, 202, 67)) else if (light) Color.rgb(235, 236, 208) else Color.rgb(115, 149, 82)
                canvas.drawRect(column * side, top + row * side, (column + 1) * side, top + (row + 1) * side, paint)
                paint.textSize = side * .2f
                paint.color = Color.DKGRAY
                if (column == 0) canvas.drawText("${8 - row}", side * .04f, top + row * side + side * .2f, paint)
                if (row == 7) canvas.drawText("${'a' + column}", (column + .84f) * side, top + 8 * side - side * .05f, paint)
                val piece = pieces[name] ?: continue
                val shape = "\u265A\u265B\u265C\u265D\u265E\u265F"["kqrbnp".indexOf(piece.lowercaseChar())].toString() + "\uFE0E"
                paint.textSize = side * .82f
                val x = column * side + (side - paint.measureText(shape)) / 2
                val y = top + row * side + side * .8f
                paint.color = if (piece.isUpperCase()) Color.rgb(249, 249, 249) else Color.rgb(87, 84, 82)
                canvas.drawText(shape, x, y, paint)
                paint.style = Paint.Style.STROKE
                paint.strokeWidth = side * .03f
                paint.color = Color.rgb(40, 38, 36)
                canvas.drawText(shape, x, y, paint)
            }
        }

        @SuppressLint("ClickableViewAccessibility")
        override fun onTouchEvent(event: MotionEvent): Boolean {
            val (row, column) = ((event.y - top) / side).toInt() to (event.x / side).toInt()
            if (event.action != MotionEvent.ACTION_DOWN || event.y < top || row !in 0..7 || column !in 0..7) return true
            val here = square(row, column)
            val from = chosen
            if (from == null || pieces[here]?.isUpperCase() == true) {
                chosen = here.takeIf { it in pieces }
            } else {
                chosen = null
                move(from, here)
                tell(JSONObject().put("move", from + here))
            }
            invalidate()
            return true
        }
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        for ((column, piece) in "rnbqkbnr".withIndex()) {
            pieces["${'a' + column}8"] = piece
            pieces["${'a' + column}7"] = 'p'
            pieces["${'a' + column}2"] = 'P'
            pieces["${'a' + column}1"] = piece.uppercaseChar()
        }
        board = Board()
        setContentView(board)
    }

    /** The move of the other side, from the test. */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        intent.getStringExtra("move")?.let { move(it.take(2), it.substring(2, 4)) }
    }
}

/** A slingshot: how far and in which direction the finger pulls decides where the bird lands. */
class SlingActivity : Activity() {
    private inner class Field : View(this) {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        private var held = false
        private var bird: Pair<Float, Float>? = null
        private var hit = false
        private val home get() = width * .25f to height * .7f

        override fun onDraw(canvas: Canvas) {
            canvas.drawColor(Color.rgb(135, 206, 235))
            paint.color = Color.rgb(90, 160, 60)
            canvas.drawRect(0f, height * .85f, width.toFloat(), height.toFloat(), paint)
            paint.color = Color.rgb(120, 72, 30)
            canvas.drawRect(home.first - 12, home.second, home.first + 12, height * .85f, paint)
            if (!hit) {
                paint.color = Color.rgb(60, 200, 60)
                canvas.drawCircle(width * .75f, height * .8f, height * .06f, paint)
            }
            paint.color = Color.RED
            (bird ?: home).let { canvas.drawCircle(it.first, it.second, height * .04f, paint) }
        }

        @SuppressLint("ClickableViewAccessibility")
        override fun onTouchEvent(event: MotionEvent): Boolean {
            val (x, y) = home
            when (event.action) {
                MotionEvent.ACTION_DOWN -> held = hypot(event.x - x, event.y - y) < height * .08f
                MotionEvent.ACTION_MOVE -> if (held) bird = event.x to event.y
                MotionEvent.ACTION_UP -> if (held) {
                    val (right, up) = x - event.x to event.y - y
                    // The way of a thrown thing, until it is as low as the pig.
                    val far = x + right * up * 2f * width / (height * .3f * height * .3f) * .5f
                    hit = hit || abs(far - width * .75f) < height * .1f
                    bird = far.coerceIn(0f, width.toFloat()) to height * .81f
                    tell(JSONObject().put("right", right).put("up", up).put("hit", hit))
                    held = false
                    postDelayed({ bird = null; invalidate() }, 1200)
                }
            }
            invalidate()
            return true
        }
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val field = Field()
        setContentView(field)
        field.windowInsetsController?.hide(WindowInsets.Type.systemBars())
    }
}
