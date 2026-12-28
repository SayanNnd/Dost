package `in`.dost.mobile

import android.accessibilityservice.AccessibilityService
import android.content.Context
import android.content.Intent
import android.graphics.Rect
import android.media.AudioManager
import android.net.Uri
import android.view.KeyEvent
import org.json.JSONArray
import org.json.JSONObject

/** The commands of the engine. crates/android/src/tools.rs decides what to do, and this does it. Runs on its own thread. */
object Hands {
    /** A sentence for the model. */
    class Refused(message: String) : Exception(message)

    private fun service() = HandsService.now
        ?: throw Refused("Dost cannot see or use other apps yet. The user must open the Dost app, tap \"Let Dost use my apps\", and turn on Dost in the Accessibility settings.")

    fun run(context: Context, name: String, args: JSONObject): Any = when (name) {
        "screen" -> service().screen()
        "node" -> service().node(args.optInt("ref"))
        "click" -> service().click(args.optInt("ref"))
        "type" -> service().type(args.optInt("ref"), args.getString("text"), args.optBoolean("replace"))
        "enter" -> service().enter(args.optInt("ref"))
        "key" -> service().key(args.getString("key"))
        "scroll" -> service().scroll(args.getString("direction"), args.optBoolean("quick"))
        "picture" -> service().picture()
        "glance" -> service().glance()
        "shot" -> service().shot(args.optJSONArray("only")?.let { Rect(it.getInt(0), it.getInt(1), it.getInt(2), it.getInt(3)) })
        "stroke" -> {
            fun at(key: String) = args.getDouble(key).toFloat()
            service().stroke(at("x"), at("y"), at("to_x"), at("to_y"), args.getLong("ms"))
        }
        "circle" -> service().circle(args.optInt("ref"), args.getLong("seconds"))
        "wipe" -> HandsService.now?.wipe() ?: "Done."
        "web" -> Reader.read(context, args.getString("url"), args.getString("script"))
        "apps" -> apps(context)
        "launch" -> {
            val intent = context.packageManager.getLaunchIntentForPackage(args.getString("package")) ?: throw Refused("This app cannot be opened.")
            // Some apps have two icons.
            args.optString("icon").takeIf { it.isNotEmpty() }?.let { intent.setClassName(args.getString("package"), it) }
            start(context, intent)
        }
        "url" -> {
            val url = Uri.parse(args.getString("url"))
            if (url.scheme != "https" && url.scheme != "http") throw Refused("Dost opens only http and https addresses.")
            start(context, Intent(Intent.ACTION_VIEW, url).addCategory(Intent.CATEGORY_BROWSABLE))
        }
        "dialler" -> dialler(context, args.getString("number"))
        "contacts" -> Daily.contacts(context, args.getString("name"))
        "dial" -> Daily.dial(context, args.getString("number"))
        "sms" -> Daily.sms(context, args.getString("number"), args.getString("text"))
        "alarm" -> Daily.alarm(context, args)
        "event" -> Daily.event(context, args)
        "setting" -> Daily.setting(context, args.getString("what"), args.optString("value"))
        "media" -> media(context, args.getString("action"))
        else -> throw Refused("The phone has no command $name.")
    }

    /** Opens the dialler with a number, or an empty one. Only the user can start the call, so the panel leaves the green button free. */
    fun dialler(context: Context, number: String): String {
        val clean = number.mapNotNull { if (it == '+') "+" else it.digitToIntOrNull()?.toString() }.joinToString("")
        return start(context, Intent(Intent.ACTION_DIAL, Uri.fromParts("tel", clean, null))).also { Dost.stepAside() }
    }

    /** The first screen of the phone, also while Dost cannot use other apps. */
    fun home(context: Context): String = HandsService.now?.key("home") ?: start(context, Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME))

    private fun start(context: Context, intent: Intent): String {
        // Android lets the accessibility service open an app from the background.
        (HandsService.now ?: context).startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        return "Opened."
    }

    /** Android reads each name from the file of its app, and for all of them that takes seconds. A new version or language has a new key. */
    private val names = java.util.concurrent.ConcurrentHashMap<String, String>()

    private fun apps(context: Context): JSONArray {
        val packages = context.packageManager
        val all = packages.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0)
        return JSONArray(all.map { val about = it.activityInfo
            val key = "${about.packageName}/${about.name} ${about.applicationInfo.sourceDir} ${context.resources.configuration.locales}"
            JSONObject().put("name", names.getOrPut(key) { it.loadLabel(packages).toString() }).put("package", it.activityInfo.packageName).put("icon", it.activityInfo.name) })
    }

    private fun media(context: Context, action: String): String {
        val audio = context.getSystemService(AudioManager::class.java)
        fun press(key: Int) = listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP).forEach { audio.dispatchMediaKeyEvent(KeyEvent(it, key)) }
        fun volume(change: Int) = audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, change, AudioManager.FLAG_SHOW_UI)
        // These buttons also belong to a call: a headset takes, holds and ends calls with them.
        if (Calls.active && action in setOf("play_pause", "next", "previous")) throw Refused("The user is in a call. Dost does not press the buttons for music now, because they could end or mute the call.")
        when (action) {
            "play_pause" -> press(KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE)
            "next" -> press(KeyEvent.KEYCODE_MEDIA_NEXT)
            "previous" -> press(KeyEvent.KEYCODE_MEDIA_PREVIOUS)
            "volume_up" -> repeat(2) { volume(AudioManager.ADJUST_RAISE) }
            "volume_down" -> repeat(2) { volume(AudioManager.ADJUST_LOWER) }
            "mute" -> volume(AudioManager.ADJUST_TOGGLE_MUTE)
            else -> throw Refused("There is no such button for sound.")
        }
        return "Done."
    }

    val KEYS = mapOf(
        "back" to AccessibilityService.GLOBAL_ACTION_BACK,
        "home" to AccessibilityService.GLOBAL_ACTION_HOME,
        "recent_apps" to AccessibilityService.GLOBAL_ACTION_RECENTS,
        "notifications" to AccessibilityService.GLOBAL_ACTION_NOTIFICATIONS,
    )
}
