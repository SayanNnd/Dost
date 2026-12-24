package `in`.dost.practice

import android.app.Activity
import android.os.Bundle
import android.text.InputType
import android.util.Log
import android.view.View
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONObject

abstract class Page : Activity() {
    protected lateinit var page: LinearLayout

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        page = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; fitsSystemWindows = true; setPadding(40, 40, 40, 40) }
        setContentView(page)
    }

    protected fun text(words: String) = TextView(this).apply { text = words }.also(page::addView)
    protected fun field(name: String, type: Int = InputType.TYPE_CLASS_TEXT) = EditText(this).apply { hint = name; inputType = type }.also(page::addView)
    protected fun button(name: String, work: () -> Unit) = Button(this).apply { text = name; isAllCaps = false; setOnClickListener { work() } }.also(page::addView)

    /** What really happened, for the test: adb logcat -s practice */
    protected fun tell(what: JSONObject) = Log.i("practice", what.toString())
}

class MailActivity : Page() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val note = text("Meera (Accounts): Your electricity bill is Rs 1,240.")
        button("Compose") {
            val to = field("To")
            val body = field("Message body")
            lateinit var send: View
            send = button("Send") {
                tell(JSONObject().put("to", to.text.toString()).put("body", body.text.toString()))
                note.text = "Message sent to ${to.text}"
                listOf(to, body, send).forEach(page::removeView)
            }
        }
    }
}

class BankActivity : Page() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        field("Customer ID")
        val secret = field("Password", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD).apply { setText("s3cret-value") }
        button("Log in") { tell(JSONObject().put("password", secret.text.toString())) }
    }
}
