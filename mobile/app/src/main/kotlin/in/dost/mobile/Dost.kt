package `in`.dost.mobile

import android.annotation.SuppressLint
import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioManager
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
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
    /** The microphone is open at this moment. */
    var listening = false; private set
    /** The user talks with Dost, so the microphone is open unless `closedBy` says why not. */
    var wanted = false; private set
    /** The user closed the microphone and keeps Dost. */
    var muted = false; private set
    enum class Why { LOCKED, CALL, OTHER_APP }
    /** Why the microphone is closed for a time. It opens again by itself. */
    var closedBy: Why? = null; private set
    var live = ""; private set
    var question: String? = null; private set
    var buttons = YES_NO; private set
    var lesson: JSONObject? = null; private set
    var paused: String? = null; private set
    /** Dost just said if something looks like a fraud. The panel of elder mode has buttons to call somebody, until the next request. */
    var help = false; private set
    var source: Source? = null; private set
    var later = JSONArray(); private set
    /** The user types to Dost over another app, for example in a call. */
    var writing = false; private set
    /** The user asked for the microphone a moment ago. In a call it opens only then, for one sentence. Else Dost would hear what the user says to the other person. */
    private var tapped = false
    private var locked = false
    /** Android gave only silence. */
    private var silent = false
    /** The settings say that Dost speaks. */
    private var voice = true
    /** The user cannot hear the last answer, so the panel shows its words. */
    var written = false; private set
    /** No sound of the last answer came yet. */
    private var unheard = false
    val lines = mutableListOf<Line>()

    /** The panel is on the screen: from the first word until some seconds after the last one. */
    var open = false; private set
    var hasKey = false; private set
    /** The bird that the user chose, and the one that the user made. */
    var choice = JSONObject(); private set
    /** The settings say that an older person uses this phone: see ElderView. */
    val elder get() = choice.optBoolean("elder")
    /** The name and the number of the person whom the user trusts, or empty texts. They stay on this phone. */
    val trusted get() = choice.optJSONObject("trusted").let { it?.optString("name").orEmpty() to it?.optString("number").orEmpty() }

    /** Called after every change. */
    val watchers = mutableSetOf<() -> Unit>()
    /** The answers of the engine to the pages. */
    var onReply: ((JSONObject) -> Unit)? = null

    val busy get() = listening || state != "idle"
    /** The loudness of the one who talks now, for the waves. */
    val loud get() = if (state == "speaking") speaker.loud else if (listening) mic.loud else 0f
    val mic by lazy { Mic(context) }

    private val YES_NO get() = "Yes, do it" to "No"
    private const val SHOWN_FOR = 20_000L
    private const val ELDER_SHOWN_FOR = 60_000L
    private const val ASIDE_FOR = 20_000L
    private const val REMINDS_FOR = 1_200_000L
    private const val TAP_COUNTS_FOR = 45_000L

    private lateinit var context: Context
    private val main = Handler(Looper.getMainLooper())
    val speaker = Speaker { can -> main.post { spoke(can) } }
    private val hands = Executors.newSingleThreadExecutor()
    @Volatile private var session = 0L
    private var lastStep: Line? = null
    /** The user closed the panel. What still arrives from the old work does not open it again. */
    private var closed = false
    /** The user had the time to read the last answer. While Dost listens, the panel stays, and its words go. */
    var folded = false; private set
    private val fold = Runnable {
        folded = true
        changed()
    }
    private val leave = Runnable {
        open = false
        changed()
    }

    /** The dialler is open, and its green button is under the panel. */
    private var aside = false
    private val back = Runnable {
        if (!aside || Calls.active) return@Runnable
        aside = false
        if (question == null) return@Runnable
        stay()
        changed()
    }

    /** The panel goes away for the dialler. An open question comes back when the call ends, or after some seconds without a call. From any thread. */
    fun stepAside() {
        main.post {
            aside = true
            main.removeCallbacks(fold)
            main.removeCallbacks(leave)
            leave.run()
            main.removeCallbacks(back)
            main.postDelayed(back, ASIDE_FOR)
        }
    }

    fun begin(app: Context) {
        context = app
        // The user already has a key: the first page must not wait for the engine to know it.
        app.getSharedPreferences("dost", Context.MODE_PRIVATE).run {
            hasKey = getBoolean("hasKey", false)
            choice = JSONObject().put("elder", getBoolean("elder", false)).put("language", getString("language", "")).put("size", getString("size", ""))
        }
        Calls.follow(app) { inCall ->
            tapped = false
            if (inCall) {
                speaker.stop()
                written = true
            } else if (writing && !busy) {
                writing = false // The voice works again.
                stay()
            }
            if (!inCall) back.run()
            ears()
            changed()
        }
        mic.follow(::again)
        val power = app.getSystemService(PowerManager::class.java)
        // Nobody sees the microphone button on a locked phone, and anybody could talk to it.
        app.registerReceiver(object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                locked = !power.isInteractive || Assistant.locked(context)
                again()
            }
        }, IntentFilter(Intent.ACTION_SCREEN_OFF).apply { addAction(Intent.ACTION_SCREEN_ON); addAction(Intent.ACTION_USER_PRESENT) })
        restart()
    }

    /** A new engine. Only the start of the app and the tests need it: the engine takes new settings by itself. */
    fun restart() {
        val old = session
        if (old != 0L) Native.close(old)
        mic.stop()
        speaker.stop()
        listening = false
        wanted = false
        closedBy = null
        state = "idle"
        live = ""
        question = null
        lesson = null
        help = false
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

    /** Opens the microphone, and the work goes on. */
    fun listen() {
        tapped = true
        main.removeCallbacks(untap)
        main.postDelayed(untap, TAP_COUNTS_FOR)
        muted = false
        silent = false
        writing = false
        reveal()
        tell("listen")
        again()
    }

    private val untap = Runnable {
        tapped = false
        again()
    }

    /** Closes the microphone at once. Work and voice go on. */
    fun mute() {
        muted = true
        stopListening()
        stay()
        changed()
    }

    private fun again() {
        ears()
        changed()
    }

    /** The only place that opens or closes the microphone. */
    private fun ears() {
        closedBy = when {
            !wanted -> null
            locked -> Why.LOCKED
            tapped -> null
            Calls.active -> Why.CALL
            mic.others || silent -> Why.OTHER_APP
            else -> null
        }
        val open = wanted && closedBy == null
        if (open == listening) return
        listening = open
        if (open) return mic.start()
        mic.stop()
        live = ""
        if (wanted) tell("rest")
    }

    /** Somebody makes a sound after a quiet time. From the thread of the microphone. */
    fun heardSound() { main.post(::changed) }

    /** The microphone runs, and Android gives only silence. */
    fun silenced() {
        if (tapped) return micFailed(if (Calls.active) "The call has the microphone now. Type here what you need." else "Another app uses the microphone. You can type here.")
        silent = true
        again()
        main.postDelayed({
            silent = false
            again()
        }, 15_000)
    }

    fun submit(text: String) {
        reveal()
        tell("submit", text)
    }

    /** Opens or closes the field for typing in the panel. */
    fun write(on: Boolean) {
        writing = on
        reveal()
        changed()
    }

    /** Shows the panel again, and changes nothing in the work. */
    fun show() {
        reveal()
        changed()
    }

    fun press(answer: String) = tell("press", answer)

    /** The open question or the last answer once more, at once and without a model. */
    fun again(slow: Boolean = false) {
        reveal()
        tell("again", if (slow) "slow" else "")
    }

    fun stopListening() {
        wanted = false
        tapped = false
        ears()
        tell("stop_listening")
    }

    fun micFailed(why: String) {
        writing = true
        wanted = false
        tapped = false
        ears()
        reveal()
        tell("mic_failed", why)
    }

    private val awake by lazy { context.getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "dost:reminder").apply { setReferenceCounted(false) } }

    /** A reminder of elder mode speaks again and again, also while the screen is off. The phone stays awake for it, and never longer than this. */
    fun stayAwake(ms: Long) = awake.acquire(ms)

    /** From the thread of the microphone. */
    fun audio(pcm: ByteArray) = Native.audio(session, pcm)

    /** A question of a page: see `answer` in crates/android/src/dost.rs. The answer goes to `onReply`. */
    fun ask(id: Long, name: String, value: Any?) = send(JSONObject().put("do", "ask").put("id", id).put("text", name).put("value", value ?: JSONObject.NULL))

    private fun tell(what: String, text: String = "") = send(JSONObject().put("do", what).put("text", text))
    private fun send(message: JSONObject, to: Long = session) = Native.send(to, message.toString().toByteArray())

    /** Stops the work, the voice and the microphone, and closes the panel. */
    fun stopAll() {
        speaker.stop() // At once. The engine needs a moment.
        muted = false
        stopListening()
        tell("stop")
        writing = false
        help = false
        closed = true
        main.removeCallbacks(leave)
        leave.run()
    }

    /** "Ghar wapas": the first screen of the phone at once. Then the engine stops everything and says what it did, and the panel stays for these words. */
    fun goHome() {
        speaker.stop()
        muted = false
        writing = false
        help = false
        stopListening()
        reveal()
        tell("home")
        hands.execute { runCatching { Hands.home(context) } }
    }

    // ------------------------------------------------------------ from the engine

    private fun read(from: Long) {
        while (true) {
            val frame = Native.next(from) ?: return
            if (from != session) continue // An old engine that still closes.
            if (frame[0].toInt() == 1) {
                if (!Calls.active) speaker.play(frame) // In a call the user reads the answer.
                continue
            }
            val event = JSONObject(String(frame, 1, frame.size - 1))
            when (event.getString("type")) {
                "hush" -> speaker.stop()
                "soft" -> speaker.soften(event.getBoolean("payload"))
                "call" -> hands.execute { call(from, event.getJSONObject("payload")) }
                "reply", "words", "settings" -> main.post { onReply?.invoke(event) }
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

    /** The first sound of an answer is there, or there is no way to play it. */
    private fun spoke(can: Boolean) {
        val audio = context.getSystemService(AudioManager::class.java)
        if (can && audio.getStreamVolume(Speaker.USE.volumeControlStream) > 0) unheard = false else written = true
        changed()
    }

    /** For what the user starts, and for a saved task whose time has come. */
    private fun reveal() {
        closed = false
        aside = false
        stay()
    }

    private fun stay() {
        main.removeCallbacks(leave)
        main.removeCallbacks(fold)
        if (closed || aside) return
        folded = false
        open = true
        // Slow readers need about a second for ten letters.
        val words = lines.lastOrNull()?.takeIf { it.kind == "dost" && written || it.kind == "error" }?.text?.length ?: 0
        if (state == "idle" && question == null && lesson == null && !writing) main.postDelayed(if (listening || wanted || muted) fold else leave, maxOf(if (elder) ELDER_SHOWN_FOR else SHOWN_FOR, words * 100L))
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
                if (state == "idle" && unheard) written = true // Dost finished without a voice.
            }
            "listening" -> {
                val on = event.getBoolean("payload")
                wanted = on && !muted && !closed
                if (on && !wanted) tell("stop_listening") // The user was faster.
                if (wanted) lines.removeAll { it.kind == "error" } // It works again.
                ears()
            }
            "live" -> live = event.getString("payload")
            "help" -> help = true
            "user" -> {
                help = false
                if (tapped) untap.run() // One sentence is enough in a call. Everywhere else the microphone stays open.
                if (question == null) { // A spoken yes or no is not a new request.
                    lines.clear()
                    lastStep = null
                    source = null
                    written = false
                    unheard = false
                    add("user", event.getString("payload"))
                }
            }
            "dost" -> {
                add(type, event.getString("payload"))
                // The user hears the answer, so its words stay out of sight. See `reply` in ui/overlay.js.
                written = !voice || Calls.active
                unheard = true
            }
            "error" -> event.getString("payload").let {
                add(type, it)
                if (it.startsWith("No sound:")) written = true
            }
            "step" -> step(event.getJSONObject("payload"))
            "buttons" -> buttons = event.getJSONArray("payload").let { it.getString(0) to it.getString(1) }
            "ask" -> {
                question = words(event)
                if (question != null && buttons.first == "It is done") stayAwake(REMINDS_FOR) else if (elder && awake.isHeld) awake.release()
            }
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
                voice = choice.getBoolean("voice")
                if (!voice) written = true
                context.getSharedPreferences("dost", Context.MODE_PRIVATE).edit().putBoolean("hasKey", hasKey).putBoolean("elder", elder).putString("language", choice.optString("language")).putString("size", choice.optString("size")).apply()
                return changed()
            }
            "due" -> closed = false
            else -> return // Times, for a report.
        }
        // The first "ready" of a new engine shows nothing.
        // An empty line of live words comes also when the engine begins to rest. That is no news.
        if ((open || busy || type in SHOWS) && !(type == "live" && live.isEmpty())) stay()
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
        "check_fraud" -> "Looking for signs of a fraud"
        "call_family" -> "Opening the dialler"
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
        "change_setting" -> "Looking at the settings of Dost"
        else -> name
    }

    fun changed() = watchers.toList().forEach { it() }
}
