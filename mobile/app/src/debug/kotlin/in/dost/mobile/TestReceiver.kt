package `in`.dost.mobile

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Base64
import android.view.View
import org.json.JSONArray
import org.json.JSONObject

/** Lets crates/android/tests/emulator.rs set up the app and see what it shows. The test taps the real buttons. xtask/src/phone.rs shows a changed page with it. */
class TestReceiver : BroadcastReceiver() {
    private companion object {
        val log = mutableListOf<String>()
    }

    override fun onReceive(context: Context, intent: Intent) {
        val text = intent.getStringExtra("text")?.let { String(Base64.decode(it, Base64.DEFAULT)) }.orEmpty()
        when (intent.getStringExtra("do")) {
            "setup" -> {
                context.getSharedPreferences("test", Context.MODE_PRIVATE).edit().putString("fixed", text).apply()
                Dost.restart()
                // As a page does it, so the key goes through the keystore of the phone.
                Dost.ask(-1, "save_settings", JSONObject().put("apiKey", "test-key").put("language", "hi-IN"))
            }
            "submit" -> Dost.submit(text)
            "trace" -> { // The first one begins it, and each next one gives what came since then.
                val said = synchronized(log) { log.joinToString("\n").also { log.clear() } }
                Dost.trace = { line -> synchronized(log) { log += "${android.os.SystemClock.uptimeMillis() / 100 % 100000 / 10.0} $line" } }
                return setResult(0, Base64.encodeToString(said.takeLast(200_000).toByteArray(), Base64.NO_WRAP), null)
            }
            "items" -> { // What Dost reads from the app in front.
                val later = goAsync()
                return kotlin.concurrent.thread {
                    val items = runCatching { HandsService.now!!.screen().toString() }.getOrElse { "error: ${it.message}" }
                    later.setResult(0, Base64.encodeToString(items.toByteArray(), Base64.NO_WRAP), null)
                    later.finish()
                }.let { }
            }
            "write" -> Dost.write(true)
            "show" -> Dost.show()
            "press" -> Dost.press(text)
            "picture" -> { // What the model would see.
                val later = goAsync()
                return kotlin.concurrent.thread {
                    val picture = runCatching { HandsService.now!!.picture() }.getOrElse { "error: ${it.message}" }
                    java.io.File(context.filesDir, "picture.txt").writeText(picture)
                    later.setResult(0, Base64.encodeToString("\"${picture.take(200)}\"".toByteArray(), Base64.NO_WRAP), null)
                    later.finish()
                }.let { }
            }
            // As a page asks it. The answer goes nowhere: the test looks at what it changes.
            "ask" -> JSONObject(text).let { Dost.ask(-1, it.getString("name"), it.opt("value")) }
            "find" -> return find(text)
            "read" -> { // The words of something in the pages.
                val later = goAsync()
                Pages.now?.evaluateJavascript("document.querySelector(${JSONObject.quote(text)})?.textContent ?? ''") { words ->
                    later.setResult(0, Base64.encodeToString(words.toByteArray(), Base64.NO_WRAP), null)
                    later.finish()
                } ?: later.finish()
                return
            }
            "reload" -> Pages.now?.reload()
        }
        val panel = HandsService.now?.panelView()
        val state = JSONObject()
            .put("hands", HandsService.now != null)
            .put("key", Dost.hasKey)
            .put("open", Dost.open)
            .put("state", Dost.state)
            .put("listening", Dost.listening)
            .put("writing", Dost.writing)
            .put("muted", Dost.muted)
            .put("closedBy", Dost.closedBy?.name.orEmpty())
            .put("loud", Dost.loud)
            .put("small", panel?.small == true)
            .put("words", panel?.findViewById<android.widget.TextView>(R.id.words)?.takeIf { it.isShown }?.text ?: "")
            .put("call", Calls.active)
            .put("guard", Dost.guard.name)
            .put("warned", Dost.warning != null)
            .put("assistant", Assistant.chosen(context))
            .put("service", TalkService.running)
            .put("question", Dost.question.orEmpty())
            .put("lines", JSONArray(Dost.lines.map { "${it.kind}: ${it.text}" }))
            .put("later", Dost.later)
            .put("yes", middle(panel?.findViewById(R.id.yes)))
            .put("no", middle(panel?.findViewById(R.id.no)))
            .put("message", middle(panel?.findViewById(R.id.message)))
            .put("send", middle(panel?.findViewById(R.id.send)))
            .put("type", middle(panel?.findViewById(R.id.type)))
            .put("close", middle(panel?.findViewById(R.id.close)))
            .put("bird", middle(panel?.findViewById(R.id.bird)))
            .put("talk", middle(panel?.findViewById(R.id.talk)))
        setResult(0, Base64.encodeToString(state.toString().toByteArray(), Base64.NO_WRAP), null)
    }

    /** The middle of something in the pages, on the screen, or null. */
    private fun find(selector: String) {
        val later = goAsync()
        fun answer(place: String) {
            later.setResult(0, Base64.encodeToString(place.toByteArray(), Base64.NO_WRAP), null)
            later.finish()
        }
        val pages = Pages.now ?: return answer("null")
        // The body has a zoom. A web view before version 128 gives the place of a thing without it, so compare the width of the body with the page.
        val script = "(() => { if (document.readyState !== 'complete' || !document.body.dataset.page) return null; const box = document.querySelector(${JSONObject.quote(selector)})?.getBoundingClientRect(); const zoom = innerWidth / document.body.getBoundingClientRect().width; return box?.width ? [(box.x + box.width / 2) * zoom, (box.y + box.height / 2) * zoom] : null })()"
        pages.evaluateJavascript(script) { found ->
            if (found == "null") return@evaluateJavascript answer(found)
            val place = IntArray(2).also(pages::getLocationOnScreen)
            val density = pages.resources.displayMetrics.density
            answer(JSONArray(found).let { JSONArray(listOf((place[0] + it.getDouble(0) * density).toInt(), (place[1] + it.getDouble(1) * density).toInt())) }.toString())
        }
    }

    private fun middle(view: View?): JSONArray? {
        if (view == null || !view.isShown) return null
        val place = IntArray(2).also(view::getLocationOnScreen)
        return JSONArray(listOf(place[0] + view.width / 2, place[1] + view.height / 2))
    }
}
