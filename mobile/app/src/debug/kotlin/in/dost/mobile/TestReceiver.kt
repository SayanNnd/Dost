package `in`.dost.mobile

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Base64
import android.view.View
import org.json.JSONArray
import org.json.JSONObject

/** Lets crates/android/tests/emulator.rs set up the app and see what it shows. The test taps the real buttons. */
class TestReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val text = intent.getStringExtra("text")?.let { String(Base64.decode(it, Base64.DEFAULT)) }.orEmpty()
        when (intent.getStringExtra("do")) {
            "setup" -> {
                Dost.prefs.setTestServer(text)
                Dost.prefs.save("test-key", "hi-IN", "simran_enhi_customer")
                Dost.restart()
            }
            "submit" -> Dost.submit(text)
        }
        val panel = HandsService.now?.panelView()
        val state = JSONObject()
            .put("hands", HandsService.now != null)
            .put("key", Dost.prefs.hasKey)
            .put("state", Dost.state)
            .put("listening", Dost.listening)
            .put("question", Dost.question.orEmpty())
            .put("lines", JSONArray(Dost.lines.map { "${it.kind}: ${it.text}" }))
            .put("later", Dost.later)
            .put("yes", middle(panel?.findViewById(R.id.yes)))
            .put("no", middle(panel?.findViewById(R.id.no)))
            .put("talk", middle(panel?.findViewById(R.id.talk)))
        setResult(0, Base64.encodeToString(state.toString().toByteArray(), Base64.NO_WRAP), null)
    }

    private fun middle(view: View?): JSONArray? {
        if (view == null || !view.isShown) return null
        val place = IntArray(2).also(view::getLocationOnScreen)
        return JSONArray(listOf(place[0] + view.width / 2, place[1] + view.height / 2))
    }
}
