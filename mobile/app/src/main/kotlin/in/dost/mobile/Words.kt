package `in`.dost.mobile

import android.content.Context
import java.util.Locale
import org.json.JSONObject

/** The labels of elder mode in the language of the user. The pages and the panel have one table: mobile/page/words.js. */
object Words {
    private lateinit var all: JSONObject

    fun load(context: Context) {
        if (::all.isInitialized) return
        val file = context.assets.open("page/words.js").bufferedReader().readText()
        all = JSONObject(file.substring(file.indexOf('{'), file.lastIndexOf('}') + 1))
    }

    /** `auto` means the language of the phone. */
    private fun language(): String {
        val chosen = Dost.choice.optString("language").substringBefore('-').ifEmpty { "auto" }
        val code = if (chosen == "auto") Locale.getDefault().language else chosen
        return all.getJSONObject("near").optString(code, code)
    }

    /** The English label itself when there is no other one. `name` takes the place of {name}. */
    fun of(label: String, name: String = "") = (all.optJSONObject(language())?.optString(label).orEmpty().ifEmpty { label }).replace("{name}", name)
}
