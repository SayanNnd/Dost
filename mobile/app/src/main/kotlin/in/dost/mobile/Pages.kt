package `in`.dost.mobile

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import android.webkit.JavascriptInterface
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import java.io.ByteArrayInputStream
import java.io.File
import kotlin.concurrent.thread
import org.json.JSONObject

/**
 * The pages of ui/ in the app of Dost: the same files as on a computer, with mobile/page/ on top. They come from the app and
 * never from the internet, so only our own code can call `DostPhone`.
 */
@SuppressLint("ViewConstructor", "SetJavaScriptEnabled")
class Pages(private val activity: MainActivity) : WebView(activity) {
    private val watch: () -> Unit = { run("window.dostState?.(${state()})") }
    var files: ValueCallback<Array<Uri>>? = null
    var microphone: PermissionRequest? = null

    init {
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true // The chats stay here.
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        settings.setSupportZoom(false)
        settings.textZoom = (resources.configuration.fontScale * 100).toInt()
        isVerticalScrollBarEnabled = false
        overScrollMode = OVER_SCROLL_NEVER
        importantForAutofill = IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        setBackgroundColor(activity.getColor(R.color.panel))
        setWebContentsDebuggingEnabled(BuildConfig.DEBUG)
        addJavascriptInterface(Door(), "DostPhone")
        webViewClient = Client()
        webChromeClient = Chrome()
        Dost.onReply = { run("window.dostReply?.($it)") }
        Dost.watchers += watch
        now = this
        Photos.file(activity).delete()
    }

    fun open(page: String) = loadUrl("$HOME/ui/app.html$page")

    /** Which page the user is on, for a new activity. */
    val place get() = url?.substringAfter('#', "")?.let { if (it.isEmpty()) "" else "#$it" }.orEmpty()

    /** The back button. `leave` runs when the pages have nothing to close. */
    fun back(leave: () -> Unit) = evaluateJavascript("window.dostBack?.() ?? false") { if (it != "true") leave() }

    fun end() {
        Dost.watchers -= watch
        if (now == this) {
            Dost.onReply = null
            now = null
        }
        destroy()
    }

    private fun run(script: String) = evaluateJavascript(script, null)

    private fun state() = JSONObject().put("hands", HandsService.now != null).put("busy", Dost.busy).put("listening", Dost.listening).put("muted", Dost.muted).put("assistant", Assistant.chosen(activity)).put("elder", Dost.elder).put("language", Dost.choice.optString("language")).put("size", Dost.choice.optString("size"))

    private fun reply(id: Long, error: String? = null) = run("window.dostReply?.(${JSONObject().put("type", "reply").put("payload", JSONObject().put("id", id).putOpt("error", error))})")

    // ------------------------------------------------------------ what the pages may call

    private inner class Door {
        @JavascriptInterface fun post(message: String) {
            val question = JSONObject(message)
            activity.runOnUiThread { answer(question.getLong("id"), question.getString("name"), question.opt("value")) }
        }

        @JavascriptInterface fun state() = this@Pages.state().toString()

        /** What the hand feels: Feel.kt. */
        @JavascriptInterface fun feel(what: String) = activity.runOnUiThread { Feel.play(this@Pages, what) }

        /** The colours at the top and at the bottom of the page, for the bars of the phone. */
        @JavascriptInterface fun bars(top: String, bottom: String) = activity.runOnUiThread { activity.colorBars(top, bottom) }
    }

    private fun answer(id: Long, name: String, value: Any?) {
        when (name) {
            "talk" -> Talk.toggle(activity)
            "do_task" -> {
                if (HandsService.now == null) return reply(id, "Dost cannot use your apps yet. Turn it on in Settings, What Dost can do.")
                // Dost works in the app in front, and that must not be its own.
                activity.moveTaskToBack(true)
                postDelayed({ Dost.submit(value.toString()) }, 500)
            }
            "open_hands" -> activity.startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
            "open_assistant" -> Assistant.openSettings(activity)
            "add_reader" -> {
                adding = id
                val choose = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
                if (runCatching { activity.startActivityForResult(choose, MainActivity.MODEL) }.isFailure) return reply(id, "This phone has no app to choose a file.")
                return // The answer comes when the file is there.
            }
            "copy" -> activity.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Dost", value.toString()))
            else -> return Dost.ask(id, name, value)
        }
        reply(id)
    }

    // ------------------------------------------------------------ the trained reader: crates/desktop/src/reply.rs

    private var adding = 0L

    /** Copies the file into the app. The old one stays until the new one is whole. */
    fun choseModel(from: Uri?) {
        val id = adding
        if (from == null) return reply(id, "No file was chosen.")
        val folder = activity.filesDir
        val files = activity.contentResolver
        thread(name = "dost-model") {
            val part = File(folder, "reply-reader.part")
            val problem = runCatching {
                val size = files.openAssetFileDescriptor(from, "r")?.use { it.length } ?: -1
                if (size > folder.usableSpace - 100_000_000) error("There is not enough free space on this phone.")
                files.openInputStream(from)!!.use { file ->
                    val start = ByteArray(4)
                    if (file.read(start) != 4 || String(start) != "GGUF") error("This is not a model for Dost. Its name is reply-reader.gguf.")
                    part.outputStream().use { out ->
                        out.write(start)
                        val block = ByteArray(1 shl 20)
                        var (done, told) = 4L to -1L
                        while (true) {
                            val read = file.read(block)
                            if (read < 0) break
                            out.write(block, 0, read)
                            done += read
                            val share = if (size > 0) 100 * done / size else 0
                            if (share != told) post { run("window.dostModel?.($share)") }
                            told = share
                        }
                    }
                }
                if (!part.renameTo(File(folder, "reply-reader.gguf"))) error("The phone did not save the file.")
            }.exceptionOrNull()
            part.delete()
            post { reply(id, problem?.let { if (it is IllegalStateException) it.message else "The phone could not read this file." }) }
        }
    }

    // ------------------------------------------------------------ the files

    private val installed by lazy { activity.packageManager.getPackageInfo(activity.packageName, 0).lastUpdateTime }

    /** A page that somebody changes at this moment: xtask/src/phone.rs puts it there. Only in the debug build, and only until the next install. */
    private fun live(path: String): ByteArray? {
        if (!BuildConfig.DEBUG) return null
        val file = File(activity.filesDir, "live/$path")
        return if (file.lastModified() > installed) runCatching { file.readBytes() }.getOrNull() else null
    }

    private inner class Client : WebViewClient() {
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
            val path = request.url.path.orEmpty().removePrefix("/")
            val type = TYPES[path.substringAfterLast('.')]
            val body = if (request.url.host == HOST && type != null && ".." !in path) (live(path) ?: runCatching { activity.assets.open(path).use { it.readBytes() } }.getOrNull()) else null
            if (body == null) return WebResourceResponse("text/plain", "utf-8", 404, "Not found", emptyMap(), ByteArrayInputStream(ByteArray(0)))
            val page = if (path == "ui/app.html") String(body).replace("</head>", "$ADDED\n</head>").toByteArray() else body
            return WebResourceResponse(type, "utf-8", 200, "OK", mapOf("Content-Security-Policy" to POLICY, "Cache-Control" to "no-store"), ByteArrayInputStream(page))
        }

        /** Every link in the pages goes to the browser of the user. */
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            if (request.url.host == HOST) return false
            if (request.url.scheme == "https") runCatching { activity.startActivity(Intent(Intent.ACTION_VIEW, request.url)) }
            return true
        }

        /** Android can end the process of the pages to get memory. The engine does not run there. */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            activity.recreate()
            return true
        }
    }

    private inner class Chrome : WebChromeClient() {
        /** Only for the test of the microphone. Dost itself hears through Mic. */
        override fun onPermissionRequest(request: PermissionRequest) {
            if (request.origin.host != HOST || request.resources.any { it != PermissionRequest.RESOURCE_AUDIO_CAPTURE }) return request.deny()
            microphone = request
            activity.askForMicrophone()
        }

        override fun onShowFileChooser(view: WebView, chosen: ValueCallback<Array<Uri>>, how: FileChooserParams): Boolean {
            files?.onReceiveValue(null)
            files = chosen
            val pictures = how.acceptTypes.any { it.startsWith("image/") }
            val camera = if (pictures) Photos.camera(activity) else null
            // Elder mode asks for the camera itself. The other pages let the user choose: a file or a new photo.
            if (camera != null && how.isCaptureEnabled && runCatching { activity.startActivityForResult(camera, MainActivity.FILE) }.isSuccess) return true
            val choose = Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*").putExtra(Intent.EXTRA_MIME_TYPES, (how.acceptTypes.filter { '/' in it }.ifEmpty { listOf("application/pdf", "image/jpeg", "image/png") }).toTypedArray())
            val both = if (camera == null) choose else Intent.createChooser(choose, null).putExtra(Intent.EXTRA_INITIAL_INTENTS, arrayOf(camera))
            if (runCatching { activity.startActivityForResult(both, MainActivity.FILE) }.isFailure) {
                files = null
                return false
            }
            return true
        }
    }

    private val forgetPhoto = Runnable { Photos.file(activity).delete() }

    fun chose(result: Int, data: Intent?) {
        val waiting = files ?: return
        files = null
        val file = data?.data
        if (result != Activity.RESULT_OK || file != null) return waiting.onReceiveValue(file?.takeIf { result == Activity.RESULT_OK }?.let { arrayOf(it) })
        // A camera gives no address back: the photo is where Photos.kt keeps it.
        removeCallbacks(forgetPhoto)
        thread(name = "dost-photo") {
            val photo = Photos.taken(activity)
            post {
                waiting.onReceiveValue(photo?.let { arrayOf(it) })
                postDelayed(forgetPhoto, 60_000)
            }
        }
    }

    fun allowMicrophone(allowed: Boolean) {
        microphone?.run { if (allowed) grant(resources) else deny() }
        microphone = null
    }

    companion object {
        /** For the tests. */
        var now: Pages? = null
            private set

        /** A name that can never be a real website. With https, a page may use the microphone and keep the chats. */
        private const val HOST = "dost.invalid"
        private const val HOME = "https://$HOST"
        private const val POLICY = "default-src 'self'; img-src 'self' blob:; style-src 'self' 'unsafe-inline'"
        private const val ADDED = "<link rel=\"stylesheet\" href=\"/page/phone.css\">\n<script defer src=\"/page/words.js\"></script>\n<script defer src=\"/page/phone.js\"></script>\n<script defer src=\"/page/family.js\"></script>"
        private val TYPES = mapOf("html" to "text/html", "css" to "text/css", "js" to "text/javascript", "woff2" to "font/woff2", "svg" to "image/svg+xml")
    }
}
