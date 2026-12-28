package `in`.dost.mobile

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.os.SystemClock
import android.util.AttributeSet
import android.view.View
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * Soft waves while the user or Dost talks, in the colours of the bird: ui/glow.js for a phone. On a computer they hang from the top edge of
 * the screen. Here they stand in the panel, because the camera and the clock are at that edge. Their height is the real loudness of the
 * microphone or of the voice.
 */
class WaveView(context: Context, attributes: AttributeSet?) : View(context, attributes) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val path = Path()
    private val dp = resources.displayMetrics.density
    private var colors = IntArray(4)
    private var talks = false
    private var works = false
    private var shown = 0f
    /** The loudness of the last moments, the newest first. It runs from the middle to both sides. */
    private val past = FloatArray(LATE + 2)
    private var walk = 0f
    /** Each voice and microphone has its own loudness, so the waves follow the share of the loudest moment. */
    private var loudest = .05f
    private var last = 0L
    private var sound = 0L
    private val again = Runnable(::invalidate)

    fun show(look: Birds.Look, state: String, open: Boolean) {
        // The front wave is orange only while the microphone is open. See docs/PRIVACY.md.
        colors = intArrayOf(look.colors['W']!!, look.colors['H']!!, look.colors['C']!!, if (open) HEARS else look.colors['H']!!)
        val (talk, work) = (open || state == "speaking") to (state != "idle" && state != "paused")
        if (talk != talks || work != works) sound = SystemClock.uptimeMillis()
        talks = talk
        works = work
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        val still = !ValueAnimator.areAnimatorsEnabled()
        val time = drawingTime
        val loud = Dost.loud
        loudest = max(.05f, max(loud, loudest * .995f))
        val level = if (still) .3f else if (loud < Mic.QUIET) 0f else loud / loudest
        if (level > 0 && !still) sound = time
        // Nobody talks and Dost does not work: low waves that stand still, until the next sound.
        val rests = !works && (still || time - sound > 3000)
        val goal = if (!talks && !works) 0f else if (!talks) .6f else if (rests && !still) .55f else 1f
        if (time - last >= 28) {
            last = time
            shown = if (still) goal else shown + (goal - shown) * .12f
            // Up at once with a word, and down softly after it.
            for (i in past.size - 1 downTo 1) past[i] = past[i - 1]
            past[0] += (level - past[0]) * (if (level > past[0]) .6f else .2f)
            if (!still) walk += .03f * (.7f + 2.2f * past[0]) // A loud word also makes the waves faster.
        }
        if (shown > .01f) waves(canvas)
        removeCallbacks(again)
        if (isAttachedToWindow && isShown && !still && (works || talks && !rests || abs(shown - goal) > .01f)) postDelayed(again, 30)
    }

    private fun waves(canvas: Canvas) {
        val (wide, high) = width.toFloat() to height.toFloat()
        val part = wide / POINTS
        WAVES.forEachIndexed { i, (deep, long, speed) ->
            path.rewind()
            path.moveTo(0f, high)
            for (n in 0..POINTS) {
                val x = n * part
                val turn = 2 * PI.toFloat() * x / (long * dp) + i * 1.9f
                val swell = .62f + .26f * sin(turn - walk * speed * 2) + .12f * sin(turn * .43f + walk * speed)
                val late = min(1f, abs(x / wide - .5f) * 2) * LATE
                val at = late.toInt()
                val loud = past[at] + (past[at + 1] - past[at]) * (late - at)
                // The waves end softly at the two corners.
                path.lineTo(x, high - deep * dp * shown * (.35f + 1.25f * loud) * swell * sqrt(sin(PI.toFloat() * min(1f, x / wide)).coerceAtLeast(0f)))
            }
            path.lineTo(wide, high)
            path.close()
            paint.color = colors[i]
            paint.alpha = (170 * min(1f, shown * 1.4f)).toInt()
            canvas.drawPath(path, paint)
        }
    }

    private companion object {
        val HEARS = Color.rgb(0xFF, 0x7A, 0x1A)
        const val LATE = 16
        const val POINTS = 44
        /** From the back to the front: depth, length of a wave, and speed. A minus goes to the left. The panel is narrower than a computer screen, so its waves are shorter. */
        val WAVES = listOf(Triple(23f, 210f, .35f), Triple(18f, 156f, -.5f), Triple(13f, 120f, .65f), Triple(8f, 92f, -.8f))
    }
}
