package `in`.dost.practice

import android.app.Activity
import android.graphics.Color
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Build
import android.os.Bundle
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.util.Log
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction
import android.widget.FrameLayout
import android.window.OnBackInvokedDispatcher
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import kotlin.concurrent.thread
import kotlin.math.abs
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

/** Built like an app for short videos: pages that a finger moves up, inside a pager that goes sideways to the next tab. Both fill the screen. */
class FeedActivity : Activity() {
    private var reel = 1
    private var tab = 0
    private lateinit var name: TextView

    private fun show() {
        name.text = if (tab == 0) "Reel $reel" else "Messages"
        Log.i("practice", JSONObject().put("tab", tab).put("reel", reel).toString())
    }

    private inner class Feed : FrameLayout(this) {
        private var from = 0f

        override fun getAccessibilityClassName() = "androidx.recyclerview.widget.RecyclerView"

        override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
            super.onInitializeAccessibilityNodeInfo(info)
            info.isScrollable = true
            if (reel > 1) info.addAction(AccessibilityAction.ACTION_SCROLL_BACKWARD)
            if (reel < 40) info.addAction(AccessibilityAction.ACTION_SCROLL_FORWARD)
        }

        @Suppress("ClickableViewAccessibility")
        override fun onTouchEvent(event: MotionEvent): Boolean {
            if (event.action == MotionEvent.ACTION_DOWN) from = event.y
            val way = from - event.y
            if (event.action == MotionEvent.ACTION_UP && abs(way) > height / 3) {
                reel = (reel + if (way > 0) 1 else -1).coerceIn(1, 40)
                show()
            }
            return true
        }
    }

    private inner class Tabs : FrameLayout(this) {
        override fun getAccessibilityClassName() = "androidx.viewpager.widget.ViewPager"

        override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
            super.onInitializeAccessibilityNodeInfo(info)
            info.isScrollable = true
            info.addAction(if (tab == 0) AccessibilityAction.ACTION_SCROLL_FORWARD else AccessibilityAction.ACTION_SCROLL_BACKWARD)
        }

        override fun performAccessibilityAction(action: Int, args: Bundle?): Boolean {
            val next = when (action) {
                AccessibilityNodeInfo.ACTION_SCROLL_FORWARD -> 1
                AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD -> 0
                else -> return super.performAccessibilityAction(action, args)
            }
            if (next == tab) return false
            tab = next
            show()
            return true
        }
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        name = TextView(this).apply { textSize = 40f; setPadding(80, 400, 0, 0) }
        setContentView(Tabs().apply {
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_YES
            addView(Feed().apply {
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_YES
                addView(name)
            })
        })
        show()
    }
}

/** Like an app for chats: a long list, a search bar that opens the real field, and a chat that covers the list. It begins in a chat, as after a pause. */
class ChatsActivity : Page() {
    private val people = (1..60).map { "Friend $it" } + listOf("Mummy", "Mummy Office")
    private var home = false

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        if (Build.VERSION.SDK_INT >= 33) onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT) { if (home) finish() else home() }
        chat("Friend 3")
    }

    private fun chat(name: String) {
        home = false
        page.removeAllViews()
        tell(JSONObject().put("chat", name))
        text("Chat with $name")
        field("Message")
    }

    private fun rows(names: List<String>) = ScrollView(this).apply {
        addView(LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            for (name in names) addView(LinearLayout(context).apply {
                orientation = LinearLayout.VERTICAL
                setOnClickListener { chat(name) }
                addView(TextView(context).apply { text = name; textSize = 24f })
                addView(TextView(context).apply { text = "Did you ask Mummy?" })
            })
        })
    }.also(page::addView)

    private fun home() {
        home = true
        page.removeAllViews()
        button("Ask AI or Search") {
            page.removeAllViews()
            val field = field("Ask AI or Search")
            var list = rows(people)
            field.addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) = Unit
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) = Unit
                override fun afterTextChanged(words: Editable) {
                    page.removeView(list)
                    list = rows(people.filter { it.contains(words.trim(), ignoreCase = true) })
                }
            })
        }
        rows(people)
    }
}
