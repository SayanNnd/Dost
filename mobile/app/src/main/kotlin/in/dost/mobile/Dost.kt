package `in`.dost.mobile

import android.annotation.SuppressLint
import android.app.Application
import android.content.Context
import android.net.Uri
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

    /** The website behind an answer. */
    class Source(val url: String, val label: String)

    var state = "idle"; private set
    var listening = false; private set
    var live = ""; private set
    var question: String? = null; private set
    var buttons = YES_NO; private set
    var lesson: JSONObject? = null; private set
    var paused: String? = null; private set
    var source: Source? = null; private set
    var later = JSONArray(); private set
    val lines = mutableListOf<Line>()

    /** The panel is on the screen: from the first word until some seconds after the last one. */
    var open = false; private set
    var hasKey = false; private set
    /** The bird that the user chose, and the one that the user made. */
    var choice = JSONObject(); private set

    /** Called after every change. */
    val watchers = mutableSetOf<() -> Unit>()
    /** The answers of the engine to the pages. */
    var onReply: ((JSONObject) -> Unit)? = null

    val busy get() = listening || state != "idle"
    val mic by lazy { Mic(context) }

    private val YES_NO get() = "Yes, do it" to "No"
    private const val SHOWN_FOR = 20_000L

    private lateinit var context: Context
    private val main = Handler(Looper.getMainLooper())
    private val speaker = Speaker()
    private val hands = Executors.newSingleThreadExecutor()
    @Volatile private var session = 0L
    private var lastStep: Line? = null
    /** The user closed the panel. What still arrives from the old work does not open it again. */
    private var closed = false
    private val leave = Runnable {
        open = false
        changed()
    }

    fun begin(app: Context) {
        context = app
        // The user already has a key: the first page must not wait for the engine to know it.
        hasKey = app.getSharedPreferences("dost", Context.MODE_PRIVATE).getBoolean("hasKey", false)
        restart()
    }

    /** A new engine. Only the start of the app and the tests need it: the engine takes new settings by itself. */
    fun restart() {
        val old = session
        if (old != 0L) Native.close(old)
        mic.stop()
        speaker.stop()
        listening = false
        state = "idle"
        live = ""
        question = null
        lesson = null
        val size = context.resources.displayMetrics
        val config = JSONObject().put("folder", context.filesDir.path).put("display", "${size.widthPixels}x${size.heightPixels} at ${size.densityDpi} dpi")
        // Only the debug build can talk to another server than Sarvam, for the tests.
        if (BuildConfig.DEBUG) context.getSharedPreferences("test", Context.MODE_PRIVATE).getString("fixed", null)?.let { config.put("fixed", JSONObject(it)) }
        val now = Native.open(config.toString().toByteArray())
        session = now
        Thread({ read(now) }, "dost-reader").start()
        changed()
    }

    // ------------------------------------------------------------ to the engine

    fun talk() {
        reveal()
        tell("talk")
    }

    fun submit(text: String) {
        reveal()
        tell("submit", text)
    }

    fun press(answer: String) = tell("press", answer)
    fun stopListening() = tell("stop_listening")

    fun micFailed(why: String) {
        reveal()
        tell("mic_failed", why)
    }

    /** From the thread of the microphone. */
    fun audio(pcm: ByteArray) = Native.audio(session, pcm)

    /** A question of a page: see `answer` in crates/android/src/dost.rs. The answer goes to `onReply`. */
    fun ask(id: Long, name: String, value: Any?) = send(JSONObject().put("do", "ask").put("id", id).put("text", name).put("value", value ?: JSONObject.NULL))

    private fun tell(what: String, text: String = "") = send(JSONObject().put("do", what).put("text", text))
    private fun send(message: JSONObject, to: Long = session) = Native.send(to, message.toString().toByteArray())

    /** Stops the work, the voice and the microphone, and closes the panel. */
    fun stopAll() {
        speaker.stop() // At once. The engine needs a moment.
        tell("stop")
        closed = true
        main.removeCallbacks(leave)
        leave.run()
    }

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
                "reply", "words" -> main.post { onReply?.invoke(event) }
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

    /** For what the user starts, and for a saved task whose time has come. */
    private fun reveal() {
        closed = false
        stay()
    }

    private fun stay() {
        main.removeCallbacks(leave)
        if (closed) return
        open = true
        // Slow readers need about a second for ten letters.
        val words = lines.lastOrNull()?.takeIf { it.kind == "dost" || it.kind == "error" }?.text?.length ?: 0
        if (!busy && question == null && lesson == null) main.postDelayed(leave, maxOf(SHOWN_FOR, words * 100L))
    }

    private fun add(kind: String, text: String) = Line(kind, text).also {
        lines += it
        if (lines.size > 40) lines.removeAt(0)
    }

    private fun words(event: JSONObject) = if (event.isNull("payload")) null else event.getString("payload")

    private fun show(type: String, event: JSONObject) {
        when (type) {
            "state" -> {
                state = event.getString("payload")
                if (state != "paused") paused = null
            }
            "listening" -> {
                listening = event.getBoolean("payload")
                if (listening) mic.start() else mic.stop()
            }
            "live" -> live = event.getString("payload")
            "user" -> if (question == null) { // A spoken yes or no is not a new request.
                lines.clear()
                lastStep = null
                source = null
                add("user", event.getString("payload"))
            }
            "dost", "error" -> add(type, event.getString("payload"))
            "step" -> step(event.getJSONObject("payload"))
            "buttons" -> buttons = event.getJSONArray("payload").let { it.getString(0) to it.getString(1) }
            "ask" -> question = words(event)
            "guide" -> lesson = event.optJSONObject("payload")
            "paused" -> paused = event.getString("payload")
            "later" -> {
                later = event.getJSONArray("payload")
                Reminders.plan(context, later)
                return changed()
            }
            "choices" -> {
                choice = event.getJSONObject("payload")
                hasKey = choice.getBoolean("hasKey")
                context.getSharedPreferences("dost", Context.MODE_PRIVATE).edit().putBoolean("hasKey", hasKey).apply()
                return changed()
            }
            "due" -> closed = false
            else -> return // Times, for a report.
        }
        // The first "ready" of a new engine shows nothing.
        if (open || busy || type in SHOWS) stay()
        changed()
    }

    private val SHOWS = setOf("user", "dost", "error", "ask", "guide", "due")

    private fun step(step: JSONObject) {
        val state = step.getString("state")
        val (name, args) = step.getString("name") to (step.optJSONObject("args") ?: JSONObject())
        if (state == "running" || state == "refused") {
            val words = words(name, args)
            lastStep = add("step", if (state == "refused") "Not done: $words" else words)
        }
        lastStep?.state = state
        if (state != "done") return
        if (name == "click") lastStep?.text = step.optString("text").ifEmpty { "Tapped" }
        // The first line of these is the address on GitHub.
        if (name.endsWith("_github_issue") || name.endsWith("_github_issues")) source = Source(step.optString("text"), "Open on GitHub")
        if (name == "read_website") source = args.optString("url").let { Source(if (it.startsWith("http")) it else "https://$it", "Open ${site(it)}") }
        // A website that Dost read says more than the search that found it.
        if (name == "look_up" && source == null) source = Source("https://duckduckgo.com/?q=${Uri.encode(args.optString("query"))}", "Open the search")
    }

    private fun site(url: String) = url.substringAfter("://").removePrefix("www.").substringBefore('/')

    private fun words(name: String, args: JSONObject) = when (name) {
        "read_screen" -> "Reading the screen"
        "open_app" -> "Opening ${args.optString("name")}"
        "look_up" -> "Looking it up"
        "read_website" -> "Reading ${site(args.optString("url"))}"
        "open_website" -> "Opening ${args.optString("url")}"
        "click" -> "Tapping"
        "type" -> "Typing \"${args.optString("text")}\""
        "press_key" -> "Pressing ${args.optString("key").replace('_', ' ')}"
        "scroll" -> "Scrolling ${args.optString("direction")}"
        "look_at_screen" -> "Looking at a picture of the screen"
        "draw" -> "Showing it on your screen"
        "media" -> "Sound: ${args.optString("action").replace('_', ' ')}"
        "wait_for_user" -> "Continuing"
        "guide" -> "Step ${args.optInt("step")} of ${args.optInt("steps")} done"
        "note" -> "Making a note"
        "checklist" -> "Checking the list"
        "plan" -> if (args.optBoolean("again")) "Planning another way" else "Planning the steps"
        "read_github_issue" -> "Reading issue ${args.optString("number")} on GitHub"
        "list_github_issues" -> "Reading the issues on GitHub"
        "do_later" -> "Saving for later: ${args.optString("task")}"
        "list_later" -> "Looking at saved tasks"
        "cancel_later" -> "Removing a saved task"
        "remember" -> "Remembering it"
        "forget" -> "Forgetting it"
        else -> name
    }

    fun changed() = watchers.toList().forEach { it() }
}
