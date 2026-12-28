package `in`.dost.mobile

import android.Manifest
import android.app.Activity
import android.app.KeyguardManager
import android.app.role.RoleManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Rect
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.service.voice.VoiceInteractionService
import android.service.voice.VoiceInteractionSession
import android.service.voice.VoiceInteractionSessionService
import android.speech.RecognitionListener
import android.speech.RecognitionService
import android.speech.SpeechRecognizer
import android.view.ContextThemeWrapper
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.widget.FrameLayout
import android.widget.Toast

/** Dost as the digital assistant of the phone, in place of Google Assistant. Only the user can choose it, in the settings of the phone. */
object Assistant {
    fun chosen(context: Context) = context.getSystemService(RoleManager::class.java).isRoleHeld(RoleManager.ROLE_ASSISTANT)

    fun locked(context: Context) = context.getSystemService(KeyguardManager::class.java).isKeyguardLocked

    /** Android has no question for this role, only its settings. Some phones have only the second page. */
    fun openSettings(context: Activity) {
        for (page in listOf(Settings.ACTION_VOICE_INPUT_SETTINGS, Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS, Settings.ACTION_SETTINGS)) {
            if (runCatching { context.startActivity(Intent(page)) }.isSuccess) return
        }
    }
}

/** Android keeps this one running while Dost is the assistant, also after a restart of the phone. */
class AssistantService : VoiceInteractionService()

class AssistantSessionService : VoiceInteractionSessionService() {
    override fun onNewSession(args: Bundle?) = AssistantSession(this)
}

/**
 * One press of the power button, or a swipe from a lower corner. With the accessibility service, the usual panel comes up over
 * the app in front, and this window stays away. Without it, this window shows the panel.
 */
class AssistantSession(context: Context) : VoiceInteractionSession(context) {
    private var panel: PanelView? = null
    private val watch: () -> Unit = { if (!Dost.open) hide() }
    private val ownWindow get() = HandsService.now == null && !MainActivity.visible

    init {
        setTheme(R.style.Unseen)
    }

    override fun onPrepareShow(args: Bundle?, flags: Int) = setUiEnabled(ownWindow && !locked())

    override fun onCreateContentView(): View {
        val dp = context.resources.displayMetrics.density
        val all = FrameLayout(context)
        panel = PanelView(ContextThemeWrapper(context, R.style.Panel), inApp = false).also {
            all.addView(it, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM).apply { setMargins((8 * dp).toInt(), 0, (8 * dp).toInt(), (16 * dp).toInt()) })
        }
        all.setOnApplyWindowInsetsListener { view, insets ->
            view.setPadding(0, 0, 0, insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime()).bottom)
            insets
        }
        return all
    }

    override fun onShow(args: Bundle?, flags: Int) {
        super.onShow(args, flags)
        if (locked()) {
            // Dost works in the apps of the user, so it does not start for a person who cannot unlock the phone.
            Toast.makeText(context, "Unlock the phone, then call Dost.", Toast.LENGTH_SHORT).show()
            return hide()
        }
        Talk.begin(context)
        if (ownWindow && Dost.open) Dost.watchers += watch else hide()
    }

    override fun onHide() {
        Dost.watchers -= watch
        super.onHide()
    }

    /** Touches beside the panel go to the app under it. */
    override fun onComputeInsets(out: Insets) {
        super.onComputeInsets(out)
        val panel = panel ?: return
        val place = IntArray(2).also(panel::getLocationInWindow)
        out.contentInsets.top = panel.rootView.height
        out.touchableInsets = Insets.TOUCHABLE_INSETS_REGION
        out.touchableRegion.set(Rect(place[0], place[1], place[0] + panel.width, place[1] + panel.height))
    }

    private fun locked() = Assistant.locked(context)
}

/**
 * Android wants a speech recognizer from every assistant, and on Android 11 other apps then get this one. Dost must not send the
 * words of other apps to Sarvam, so it gives the work to the recognizer that the phone already has.
 */
class Recognizer : RecognitionService() {
    private var real: SpeechRecognizer? = null

    override fun onStartListening(intent: Intent, caller: Callback) {
        val other = packageManager.queryIntentServices(Intent(SERVICE_INTERFACE), 0).map { it.serviceInfo }.firstOrNull { it.packageName != packageName }
            ?: return caller.error(SpeechRecognizer.ERROR_CLIENT)
        real?.destroy()
        real = SpeechRecognizer.createSpeechRecognizer(this, ComponentName(other.packageName, other.name)).apply {
            setRecognitionListener(Pass(caller))
            startListening(intent)
        }
    }

    override fun onStopListening(caller: Callback) { real?.stopListening() }
    override fun onCancel(caller: Callback) { real?.cancel() }

    override fun onDestroy() {
        real?.destroy()
        super.onDestroy()
    }

    /** The app that asked can be gone. */
    private class Pass(private val to: Callback) : RecognitionListener {
        private fun tell(what: () -> Unit) { runCatching(what) }
        override fun onReadyForSpeech(params: Bundle?) = tell { to.readyForSpeech(params) }
        override fun onBeginningOfSpeech() = tell { to.beginningOfSpeech() }
        override fun onRmsChanged(level: Float) = tell { to.rmsChanged(level) }
        override fun onBufferReceived(buffer: ByteArray?) = tell { to.bufferReceived(buffer) }
        override fun onEndOfSpeech() = tell { to.endOfSpeech() }
        override fun onError(code: Int) = tell { to.error(code) }
        override fun onResults(results: Bundle?) = tell { to.results(results) }
        override fun onPartialResults(results: Bundle?) = tell { to.partialResults(results) }
        override fun onEvent(type: Int, params: Bundle?) = Unit
    }
}

/**
 * A window that nobody sees, for a moment, over the app in front. Android gives the microphone only to an app that the user sees, and
 * the shortcuts and the button of a headset can start only an activity.
 */
class AssistActivity : Activity() {
    private var began = false
    private val main = Handler(Looper.getMainLooper())
    private val watch: () -> Unit = { if (TalkService.running) leave() }

    override fun onResume() {
        super.onResume()
        if (began) return
        began = true
        when (intent.action) {
            MainActivity.TALK -> if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) go { Talk.toggle(this) }
                else requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.POST_NOTIFICATIONS), 1)
            GUARD -> go { Talk.guard(this) }
            WRITE -> go { if (Dost.hasKey && HandsService.now != null) Dost.write(true) else Talk.begin(this) }
            else -> go { Talk.begin(this) }
        }
    }

    override fun onRequestPermissionsResult(code: Int, permissions: Array<out String>, results: IntArray) {
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) go { if (intent.action == GUARD) Talk.guard(this) else Talk.toggle(this) }
        else go { Dost.micFailed(MainActivity.NO_MICROPHONE) }
    }

    /** Stays until the service has the microphone. Without a service to wait for, it goes at once. */
    private fun go(work: () -> Unit) {
        // Without the accessibility service there is no panel over other apps, so the app itself comes up.
        if (HandsService.now == null) {
            startActivity(Intent(this, MainActivity::class.java).apply { if (Dost.hasKey) action = MainActivity.TALK })
            return finish()
        }
        Dost.watchers += watch
        work()
        main.postDelayed(::leave, if (Talk.starting && !TalkService.running) 1500 else 0)
    }

    private fun leave() {
        if (!isFinishing) finish()
    }

    override fun onDestroy() {
        Dost.watchers -= watch
        super.onDestroy()
    }

    companion object {
        const val WRITE = "in.dost.mobile.WRITE"
        const val GUARD = "in.dost.mobile.GUARD"
    }
}
