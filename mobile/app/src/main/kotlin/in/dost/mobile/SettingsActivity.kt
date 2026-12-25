package `in`.dost.mobile

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.provider.Settings
import android.view.LayoutInflater
import android.view.View
import android.view.WindowManager
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.Spinner
import android.widget.TextView
import org.json.JSONArray
import org.json.JSONObject

class SettingsActivity : Activity() {
    private val tables by lazy { JSONObject(String(Native.tables())) }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        if (!BuildConfig.DEBUG) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE) // No pictures of the key.
        setContentView(R.layout.settings)
        findViewById<View>(R.id.page).keepInside((20 * resources.displayMetrics.density).toInt())
        val key = findViewById<EditText>(R.id.key)
        val said = findViewById<TextView>(R.id.said)
        if (Dost.prefs.hasKey) key.hint = getString(R.string.key_saved)
        val language = choices(R.id.language, "languages", Dost.prefs.language ?: tables.getString("language"))
        val bird = showBirds(findViewById(R.id.birds), Dost.mascot)

        findViewById<Button>(R.id.hear).setOnClickListener {
            said.text = ""
            Dost.onSample = { problem -> said.text = problem.orEmpty() }
            Dost.sample(bird(), language(), key.text.toString().trim())
        }
        findViewById<Button>(R.id.save).setOnClickListener {
            if (!Dost.prefs.hasKey && key.text.isBlank()) {
                key.error = getString(R.string.key_text)
                return@setOnClickListener
            }
            Dost.prefs.save(key.text.toString().trim(), language(), bird())
            key.text.clear()
            key.hint = getString(R.string.key_saved)
            Dost.restart()
            said.setText(R.string.saved)
        }
    }

    override fun onResume() {
        super.onResume()
        findViewById<TextView>(R.id.hands).apply {
            val on = HandsService.now != null
            setText(if (on) R.string.hands_on else R.string.hands_off)
            setBackgroundResource(if (on) R.drawable.raised else R.drawable.question)
            setOnClickListener { startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) }
        }
    }

    override fun onDestroy() {
        Dost.onSample = null
        super.onDestroy()
    }

    /** Fills a list with pairs of code and name. Returns a function that gives the chosen code. */
    private fun choices(id: Int, table: String, chosen: String): () -> String {
        val pairs = tables.getJSONArray(table).let { all -> List(all.length()) { all.get(it) as JSONArray } }
        val list = findViewById<Spinner>(id)
        list.adapter = ArrayAdapter(this, android.R.layout.simple_spinner_dropdown_item, pairs.map { it.getString(1) })
        list.setSelection(pairs.indexOfFirst { it.getString(0) == chosen }.coerceAtLeast(0))
        return { pairs[list.selectedItemPosition].getString(0) }
    }
}

/** The five birds of the computer, in cards. Returns a function that gives the id of the chosen one. */
fun showBirds(list: LinearLayout, chosen: String): () -> String {
    var id = chosen
    for ((key, bird) in Birds.all(list.context)) {
        val card = LayoutInflater.from(list.context).inflate(R.layout.bird, list, false)
        card.findViewById<BirdView>(R.id.bird).bird = key
        card.findViewById<TextView>(R.id.name).text = bird.name
        card.findViewById<TextView>(R.id.about).text = bird.about
        card.isSelected = key == id
        card.setOnClickListener {
            id = key
            for (i in 0 until list.childCount) list.getChildAt(i).let { it.isSelected = it === card }
        }
        list.addView(card)
    }
    return { id }
}
