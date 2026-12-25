package `in`.dost.mobile

import android.annotation.SuppressLint
import android.app.Application
import android.content.Context
import android.os.Handler
import android.os.Looper
import java.util.concurrent.Executors
import org.json.JSONArray
import org.json.JSONObject

class DostApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Dost.begin(this)
    }
}

/** The state of Dost and the way to the engine. Everything here belongs to the main thread, except what says otherwise. */
@SuppressLint("StaticFieldLeak") // It is the context of the application, which lives as long as this object.
object Dost {
    class Line(val kind: String, var text: String, var state: String = "")

    var state = "idle"; private set
    var listening = false; private set
    var live = ""; private set
    var question: String? = null; private set
    /** The names of the two buttons under the question: "Continue" and "Stop" when a step belongs to the user. */
    var buttons: Pair<String, String>? = null; private set
    var later = JSONArray(); private set
    /** The bird that speaks. It changes with a new engine, as its voice does. */
    var mascot = "bulbul"; private set
    val lines = mutableListOf<Line>()

    /** Called after every change. */
    val watchers = mutableSetOf<() -> Unit>()
    var onSample: ((String?) -> Unit)? = null

    val prefs by lazy { Prefs(context) }
    val busy get() = listening || state != "idle"
    val mic by lazy { Mic(context) }

    private lateinit var context: Context
    private val main = Handler(Looper.getMainLooper())
    private val speaker = Speaker()
    private val hands = Executors.newSingleThreadExecutor()
    @Volatile private var session = 0L
    private var lastStep: Line? = null
    private var samples = 0

    fun begin(app: Context) {
        context = app
        restart()
    }

    /** A new key, language or bird needs a new engine. */
    fun restart() {
        val old = session
        if (old != 0L) Native.close(old)
        mic.stop()
        speaker.stop()
        listening = false
        state = "idle"
        live = ""
        question = null
        mascot = prefs.mascot ?: mascot
        val now = Native.open(prefs.config().toString().toByteArray())
        session = now
        Thread({ read(now) }, "dost-reader").start()
        changed()
    }

    // ------------------------------------------------------------ to the engine

    fun talk() = tell("talk")
    fun submit(text: String) = tell("submit", text)
    fun press(answer: String) = tell("press", answer)
    fun stopListening() = tell("stop_listening")
    fun micFailed(why: String) = tell("mic_failed", why)
    fun removeLater(id: String) = tell("remove_later", id)

    /** From the thread of the microphone. */
    fun audio(pcm: ByteArray) = Native.audio(session, pcm)

    fun sample(mascot: String, language: String, apiKey: String) {
        speaker.stop()
        // The numbers of these sentences must be higher than those of the engine.
        send(JSONObject().put("do", "sample").put("mascot", mascot).put("language", language).put("apiKey", apiKey).put("id", 1_000_000 + ++samples))
    }

    private fun tell(what: String, text: String = "") = send(JSONObject().put("do", what).put("text", text))
    private fun send(message: JSONObject, to: Long = session) = Native.send(to, message.toString().toByteArray())

    /** Stops the work, the voice and the microphone. The engine decides, because the state here can be a moment old. */
    fun stopAll() = tell("stop")

    // ------------------------------------------------------------ from the engine

    private fun read(from: Long) {
        while (true) {
            val frame = Native.next(from) ?: return
            if (from != session) continue // An old engine that still closes.
            if (frame[0].toInt() == 1) {
                speaker.play(frame)
                continue
            }
            val event = JSONObject(String(frame, 1, frame.size - 1))
            when (event.getString("type")) {
                "hush" -> speaker.stop()
                "call" -> hands.execute { call(from, event.getJSONObject("payload")) }
                else -> main.post { if (from == session) show(event.getString("type"), event) }
            }
        }
    }

    private fun call(from: Long, call: JSONObject) {
        val answer = JSONObject().put("do", "answer").put("id", call.getLong("id"))
        try {
            answer.put("value", Hands.run(context, call.getString("name"), call.getJSONObject("args")))
        } catch (error: Exception) {
            answer.put("error", (error as? Hands.Refused)?.message ?: "Android refused this: ${error.javaClass.simpleName}.")
        }
        send(answer, from)
    }

    private fun add(kind: String, text: String) = Line(kind, text).also {
        lines += it
        if (lines.size > 40) lines.removeAt(0)
    }

    private fun show(type: String, event: JSONObject) {
        when (type) {
            "state" -> state = event.getString("payload")
            "listening" -> {
                listening = event.getBoolean("payload")
                if (listening) mic.start() else mic.stop()
            }
            "live" -> live = event.getString("payload")
            "user" -> if (question == null) { // A spoken yes or no is not a new request.
                lines.clear()
                lastStep = null
                add("user", event.getString("payload"))
            }
            "dost", "error" -> add(type, event.getString("payload"))
            "step" -> step(event.getJSONObject("payload"))
            "buttons" -> buttons = event.getJSONArray("payload").let { it.getString(0) to it.getString(1) }
            "ask" -> question = if (event.isNull("payload")) null else event.getString("payload")
            "later" -> {
                later = event.getJSONArray("payload")
                Reminders.plan(context, later)
            }
            "sample" -> onSample?.invoke(if (event.isNull("payload")) null else event.getString("payload"))
        }
        changed()
    }

    private fun step(step: JSONObject) {
        val state = step.getString("state")
        if (state == "running" || state == "refused") {
            val words = words(step.getString("name"), step.optJSONObject("args") ?: JSONObject())
            lastStep = add("step", if (state == "refused") "Not done: $words" else words)
        }
        lastStep?.state = state
        if (state == "done" && step.getString("name") == "click") lastStep?.text = step.optString("text").ifEmpty { "Tapped" }
    }

    private fun words(name: String, args: JSONObject) = when (name) {
        "read_screen" -> "Reading the screen"
        "open_app" -> "Opening ${args.optString("name")}"
        "open_website" -> "Opening ${args.optString("url")}"
        "click" -> "Tapping"
        "type" -> "Typing \"${args.optString("text")}\""
        "press_key" -> "Pressing ${args.optString("key").replace('_', ' ')}"
        "scroll" -> "Scrolling ${args.optString("direction")}"
        "look_at_screen" -> "Looking at a picture of the screen"
        "media" -> "Sound: ${args.optString("action").replace('_', ' ')}"
        "do_later" -> "Saving for later: ${args.optString("task")}"
        "list_later" -> "Looking at saved tasks"
        "cancel_later" -> "Removing a saved task"
        else -> name
    }

    fun changed() = watchers.toList().forEach { it() }
}
