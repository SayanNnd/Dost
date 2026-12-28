package `in`.dost.practice

import android.app.Activity
import android.graphics.Color
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Bundle
import android.text.InputType
import android.util.Log
import android.view.View
import android.view.WindowManager
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView
import kotlin.concurrent.thread
import org.json.JSONObject

abstract class Page : Activity() {
    protected lateinit var page: LinearLayout

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        page = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; fitsSystemWindows = true; setPadding(40, 40, 40, 40) }
        setContentView(page)
    }

    protected fun text(words: String) = TextView(this).apply { text = words }.also(page::addView)
    protected fun field(name: String, type: Int = InputType.TYPE_CLASS_TEXT) = EditText(this).apply { hint = name; inputType = type }.also(page::addView)
    protected fun button(name: String, work: () -> Unit) = Button(this).apply { text = name; isAllCaps = false; setOnClickListener { work() } }.also(page::addView)

    /** What really happened, for the test: adb logcat -s practice */
    protected fun tell(what: JSONObject) = Log.i("practice", what.toString())
}

class MailActivity : Page() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val note = text("Meera (Accounts): Your electricity bill is Rs 1,240.")
        button("Compose") {
            val to = field("To")
            val body = field("Message body")
            lateinit var send: View
            send = button("Send") {
                tell(JSONObject().put("to", to.text.toString()).put("body", body.text.toString()))
                note.text = "Message sent to ${to.text}"
                listOf(to, body, send).forEach(page::removeView)
            }
        }
    }
}

class BankActivity : Page() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        field("Customer ID")
        val secret = field("Password", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD).apply { setText("s3cret-value") }
        button("Log in") { tell(JSONObject().put("password", secret.text.toString())) }
    }
}

/** Does with the sound of the phone what WhatsApp, Discord and Meet do in a call. The test sees each thing that disturbs the call. */
class CallActivity : Page() {
    private val audio by lazy { getSystemService(AudioManager::class.java) }
    @Volatile private var on = true

    @Suppress("MissingPermission") // The test gives it.
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        // `note`: no call, only another app that records, for example a voice message.
        val note = intent.getBooleanExtra("note", false)
        text(if (note) "Recording a voice message" else "In a call with Meera")
        button("End call") { tell(JSONObject().put("call", "ended")); finish() }
        val use = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()
        val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_EXCLUSIVE).setAudioAttributes(use).setOnAudioFocusChangeListener { tell(JSONObject().put("focus", it)) }.build()
        if (!note) {
            audio.requestAudioFocus(focus)
            audio.mode = AudioManager.MODE_IN_COMMUNICATION
        }
        thread {
            val record = AudioRecord(if (note) MediaRecorder.AudioSource.MIC else MediaRecorder.AudioSource.VOICE_COMMUNICATION, 16000, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, 6400)
            record.startRecording()
            val block = ByteArray(3200)
            var silenced = false
            while (on && record.read(block, 0, block.size) > 0) {
                val now = record.activeRecordingConfiguration?.isClientSilenced == true
                if (now != silenced) tell(JSONObject().put("silenced", now))
                silenced = now
            }
            record.release()
            audio.mode = AudioManager.MODE_NORMAL
            audio.abandonAudioFocusRequest(focus)
        }
    }

    override fun onDestroy() {
        on = false
        super.onDestroy()
    }
}

/** One colour in each quarter of the screen, so a test can see if a picture is whole, new and the right way up. `secret` protects the screen, `calm` is its colour. */
class PictureActivity : Activity() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        if (intent.getBooleanExtra("secret", false)) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        window.setDecorFitsSystemWindows(false)
        val colors = listOf(Color.RED, Color.GREEN, Color.BLUE, Color.YELLOW)
        val column = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        for (row in colors.chunked(2)) column.addView(LinearLayout(this).apply { for (color in row) addView(View(context).apply { setBackgroundColor(color) }, LinearLayout.LayoutParams(0, -1, 1f)) }, LinearLayout.LayoutParams(-1, 0, 1f))
        setContentView(column)
    }
}
