package `in`.dost.mobile

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.view.ContextThemeWrapper
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
import android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.window.OnBackInvokedDispatcher

/** The app of Dost: the pages, and the bird over them while it talks or works. */
class MainActivity : Activity() {
    private lateinit var pages: Pages
    private lateinit var panel: PanelView
    private lateinit var top: View
    private lateinit var bottom: View
    private var shown = false
    private val watch: () -> Unit = {
        // Over the bar at the bottom of the pages. The first page of elder mode has no bar.
        val under = ((if (Dost.elder) 8 else 84) * resources.displayMetrics.density).toInt()
        (panel.layoutParams as FrameLayout.LayoutParams).let { place ->
            if (place.bottomMargin != under) panel.layoutParams = place.apply { bottomMargin = under }
        }
        if (shown != Dost.open) {
            shown = Dost.open
            if (shown) panel.enter() else panel.leave { panel.visibility = View.GONE }
        }
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        // Android 15 and newer always draw an app under the bars. Before that, the bars are black without this.
        if (Build.VERSION.SDK_INT < 35) {
            window.setDecorFitsSystemWindows(false)
            @Suppress("DEPRECATION")
            window.statusBarColor = Color.TRANSPARENT
            @Suppress("DEPRECATION")
            window.navigationBarColor = Color.TRANSPARENT
        }
        pages = Pages(this)
        panel = PanelView(ContextThemeWrapper(this, R.style.Panel), inApp = true).apply { visibility = View.GONE }
        top = View(this)
        bottom = View(this)
        val middle = FrameLayout(this)
        middle.addView(pages, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        val dp = resources.displayMetrics.density
        middle.addView(panel, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM).apply { setMargins((8 * dp).toInt(), 0, (8 * dp).toInt(), (84 * dp).toInt()) })
        val all = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        all.addView(top, LinearLayout.LayoutParams(MATCH_PARENT, 0))
        all.addView(middle, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        all.addView(bottom, LinearLayout.LayoutParams(MATCH_PARENT, 0))
        // Android draws an app under its own bars and the keyboard. This keeps the pages away from them.
        all.setOnApplyWindowInsetsListener { view, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime())
            view.setPadding(bars.left, 0, bars.right, 0)
            for ((bar, height) in listOf(top to bars.top, bottom to bars.bottom)) bar.layoutParams = bar.layoutParams.apply { this.height = height }
            WindowInsets.CONSUMED
        }
        setContentView(all)
        window.isNavigationBarContrastEnforced = false // The theme says it too, but this phone may have a theme of its own.
        color(getColor(R.color.panel), getColor(R.color.base))
        if (Build.VERSION.SDK_INT >= 33) onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, ::goBack)
        Dost.watchers += watch
        watch()
        pages.open(state?.getString("place").orEmpty())
        if (state == null) handle(intent)
    }

    override fun onDestroy() {
        Dost.watchers -= watch
        pages.end()
        super.onDestroy()
    }

    override fun onSaveInstanceState(state: Bundle) {
        super.onSaveInstanceState(state)
        state.putString("place", pages.place)
    }

    /** The colours come from the page, as `rgb(1, 2, 3)`. */
    fun colorBars(top: String, bottom: String) {
        fun read(text: String) = Regex("\\d+").findAll(text).take(3).map { it.value.toInt() }.toList().takeIf { text.startsWith("rgb") && it.size == 3 }?.let { Color.rgb(it[0], it[1], it[2]) }
        color(read(top) ?: return, read(bottom) ?: return)
    }

    private fun color(above: Int, below: Int) {
        top.setBackgroundColor(above)
        bottom.setBackgroundColor(below)
        val light = (if (Color.luminance(above) > .4) APPEARANCE_LIGHT_STATUS_BARS else 0) or (if (Color.luminance(below) > .4) APPEARANCE_LIGHT_NAVIGATION_BARS else 0)
        window.insetsController?.setSystemBarsAppearance(light, APPEARANCE_LIGHT_STATUS_BARS or APPEARANCE_LIGHT_NAVIGATION_BARS)
    }

    private fun goBack() = pages.back { moveTaskToBack(true) }

    @Deprecated("Android 13 and newer use the callback in onCreate.")
    override fun onBackPressed() = goBack()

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

    private fun hears() = checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    /** For the test of the microphone in the pages. */
    fun askForMicrophone() = if (hears()) pages.allowMicrophone(true) else requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), TEST)

    override fun onRequestPermissionsResult(code: Int, permissions: Array<out String>, results: IntArray) {
        when {
            code == TEST -> pages.allowMicrophone(hears())
            hears() -> Talk.toggle(this)
            else -> Dost.micFailed(NO_MICROPHONE)
        }
    }

    @Deprecated("The new way needs a library.")
    override fun onActivityResult(code: Int, result: Int, data: Intent?) {
        if (code == FILE) pages.chose(result, data)
        if (code == MODEL) pages.choseModel(data?.data?.takeIf { result == RESULT_OK })
    }

    companion object {
        const val TALK = "in.dost.mobile.TALK"
        const val ASK = 1
        const val MODEL = 4
        const val NO_MICROPHONE = "Dost cannot hear you without the microphone. Type here, or allow it in the settings of the phone, under Apps, Dost, Permissions."
        const val FILE = 2
        private const val TEST = 3
        var visible = false
            private set
    }
}

/** What the microphone button does, in the app and in the panel: it opens and closes the microphone. The cross stops everything. */
object Talk {
    /** The service for the microphone was asked to start. */
    var starting = false
        private set

    /** The user called Dost: with the gesture of the phone, a shortcut or a headset. It never stops the work that goes on. */
    fun begin(context: Context) {
        when {
            !Dost.hasKey -> open(context, Intent(context, MainActivity::class.java)) // The pages ask for the key.
            Dost.listening || Dost.busy && context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED -> Dost.show()
            context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED -> Dost.write(true)
            else -> toggle(context)
        }
    }

    fun toggle(context: Context) {
        if (!Dost.hasKey) return open(context, Intent(context, MainActivity::class.java)) // The pages ask for the key.
        starting = false
        if (Dost.listening) return Dost.mute()
        withMicrophone(context, MainActivity.TALK, Dost::listen)
    }

    /** The user said yes to a check of this call. */
    fun guard(context: Context) {
        starting = false
        withMicrophone(context, AssistActivity.GUARD, Dost::startGuard)
    }

    private fun withMicrophone(context: Context, action: String, work: () -> Unit) {
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            val ask = arrayOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.POST_NOTIFICATIONS)
            return if (context is Activity) context.requestPermissions(ask, MainActivity.ASK) else open(context, over(context, action))
        }
        // Android allows the microphone only to a service that started while the user saw the app, or to the assistant of the phone.
        if (!TalkService.running) {
            val may = MainActivity.visible || context is Activity || Assistant.chosen(context)
            if (!may || runCatching { context.startForegroundService(Intent(context, TalkService::class.java)) }.isFailure) return open(context, over(context, action))
            starting = true
        }
        work()
    }

    /** Dost stays over the app in front, except when it has no panel there. */
    private fun over(context: Context, action: String) = Intent(context, if (HandsService.now == null) MainActivity::class.java else AssistActivity::class.java).setAction(action)

    /** The panel goes away, and Dost stops everything. */
    fun end(context: Context) {
        Dost.stopAll()
        context.stopService(Intent(context, TalkService::class.java))
    }

    /** "Ghar wapas" of elder mode: Dost stops everything, the phone shows its first screen, and the panel stays for the last words. */
    fun home(context: Context) {
        Dost.goHome()
        context.stopService(Intent(context, TalkService::class.java))
    }

    private fun open(context: Context, intent: Intent) = context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
}
