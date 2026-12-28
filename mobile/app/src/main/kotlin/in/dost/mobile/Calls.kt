package `in`.dost.mobile

import android.content.Context
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.Looper

/**
 * If the user is in a call: of the phone, WhatsApp, Meet, Discord or another app. Android tells only that, and never with whom.
 * Dost never takes the audio focus, never speaks into a call, and opens the microphone there only for one sentence after a tap.
 */
object Calls {
    private lateinit var audio: AudioManager
    private val main = Handler(Looper.getMainLooper())
    private var before = false

    val active get() = audio.mode > AudioManager.MODE_RINGTONE

    /** `changed` runs on the main thread when a call begins or ends. */
    fun follow(context: Context, changed: (Boolean) -> Unit) {
        audio = context.getSystemService(AudioManager::class.java)
        before = active
        val look = {
            val now = active
            if (now != before) {
                before = now
                changed(now)
            }
        }
        if (Build.VERSION.SDK_INT >= 31) audio.addOnModeChangedListener(context.mainExecutor) { look() }
        else main.post(object : Runnable {
            override fun run() {
                look()
                main.postDelayed(this, 1500)
            }
        })
    }
}
