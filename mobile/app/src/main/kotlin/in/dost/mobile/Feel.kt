package `in`.dost.mobile

import android.os.Build
import android.view.HapticFeedbackConstants
import android.view.View
import android.view.animation.PathInterpolator

/** What the hand feels, and how things move. Android plays only what the phone can do, and nothing if the user turned touch feedback off. */
object Feel {
    /** The curve of the pages: cubic-bezier(.2, .9, .2, 1). */
    val CURVE = PathInterpolator(.2f, .9f, .2f, 1f)

    private val new = Build.VERSION.SDK_INT >= 34
    private var last: Any = ""

    fun play(view: View, what: String) {
        view.performHapticFeedback(
            when (what) {
                "tick" -> if (new) HapticFeedbackConstants.SEGMENT_TICK else HapticFeedbackConstants.CLOCK_TICK
                "on" -> if (new) HapticFeedbackConstants.TOGGLE_ON else HapticFeedbackConstants.CONTEXT_CLICK
                "off" -> if (new) HapticFeedbackConstants.TOGGLE_OFF else HapticFeedbackConstants.CLOCK_TICK
                "listen" -> HapticFeedbackConstants.CONTEXT_CLICK
                "ask" -> HapticFeedbackConstants.LONG_PRESS
                "done" -> HapticFeedbackConstants.CONFIRM
                "no" -> HapticFeedbackConstants.REJECT
                else -> HapticFeedbackConstants.VIRTUAL_KEY
            },
        )
    }

    /** Dost listens, asks, has an answer or has a problem. The user may look somewhere else, so each of these is felt once. */
    fun follow(view: View) {
        val line = Dost.lines.lastOrNull()
        val (what, now) = when {
            Dost.question != null -> "ask" to Dost.question
            Dost.paused != null -> "ask" to Dost.paused
            Dost.lesson != null -> "ask" to Dost.lesson?.optInt("step")
            Dost.listening -> "listen" to true
            line?.kind == "error" -> "no" to line
            line?.kind == "dost" -> "done" to line
            else -> "" to null
        }
        val key = what to now
        if (key == last) return
        last = key
        if (what.isNotEmpty()) play(view, what)
    }
}
