package `in`.dost.mobile

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle

class MainActivity : Activity() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        setContentView(DostView(this, overOthers = false))
        if (!Dost.prefs.hasKey) startActivity(Intent(this, SettingsActivity::class.java))
        if (state == null) handle(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    /** The panel cannot start the microphone alone, so it opens this screen. */
    private fun handle(intent: Intent) {
        if (intent.action == TALK) Talk.toggle(this)
    }

    override fun onResume() {
        super.onResume()
        visible = true
        Dost.changed()
    }

    override fun onPause() {
        visible = false
        Dost.changed()
        super.onPause()
    }

    override fun onRequestPermissionsResult(code: Int, permissions: Array<out String>, results: IntArray) {
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) Talk.toggle(this)
        else Dost.micFailed("Dost cannot hear you without the microphone. You can type your request.")
    }

    companion object {
        const val TALK = "in.dost.mobile.TALK"
        var visible = false
            private set
    }
}

/** What the face and the text field do, in the app and in the panel. */
object Talk {
    fun toggle(context: Context) {
        if (!Dost.prefs.hasKey) return open(context, Intent(context, SettingsActivity::class.java))
        val starts = !Dost.busy
        if (starts) {
            if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
                // Before Android 13 the notification with the stop button needs no permission.
                val ask = if (Build.VERSION.SDK_INT >= 33) arrayOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.POST_NOTIFICATIONS) else arrayOf(Manifest.permission.RECORD_AUDIO)
                return if (context is Activity) context.requestPermissions(ask, 1) else open(context, Intent(context, MainActivity::class.java).setAction(MainActivity.TALK))
            }
            // Android allows the microphone only to a service that started while the user was in the app.
            if (!TalkService.running) {
                if (!MainActivity.visible && context !is MainActivity) return open(context, Intent(context, MainActivity::class.java).setAction(MainActivity.TALK))
                context.startForegroundService(Intent(context, TalkService::class.java))
            }
        }
        Dost.talk()
    }

    fun submit(context: Context, text: String) {
        if (Dost.prefs.hasKey) Dost.submit(text) else open(context, Intent(context, SettingsActivity::class.java))
    }

    /** The panel goes away, and Dost stops everything. */
    fun end(context: Context) {
        Dost.stopAll()
        context.stopService(Intent(context, TalkService::class.java))
    }

    private fun open(context: Context, intent: Intent) = context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
}
