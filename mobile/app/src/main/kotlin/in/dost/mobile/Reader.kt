package `in`.dost.mobile

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.view.View
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import java.io.ByteArrayInputStream
import java.net.Inet6Address
import java.net.InetAddress
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import org.json.JSONObject

/**
 * Reads a website that the user does not see: crates/app/src/reader.rs for a phone. It cannot call the app, keeps no cookies and
 * knows no account of the user. The rules about addresses are in crates/core/src/agent/web.rs, and this checks where a name leads.
 */
object Reader {
    private const val LIMIT = 10_000L

    private fun isPublic(place: InetAddress): Boolean {
        val bytes = place.address.map { it.toInt() and 255 }
        val shared = bytes.size == 4 && (bytes[0] == 0 || bytes[0] == 100 && bytes[1] in 64..127)
        val own = place is Inet6Address && bytes[0] and 0xfe == 0xfc
        return !(shared || own || place.isLoopbackAddress || place.isAnyLocalAddress || place.isLinkLocalAddress || place.isSiteLocalAddress || place.isMulticastAddress)
    }

    /** False for this phone and the home network. A public name can lead there too. */
    private fun leadsOut(host: String?) = runCatching { InetAddress.getAllByName(host!!).all(::isPublic) }.getOrDefault(false)

    private object Client : WebViewClient() {
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            if (request.url.scheme !in listOf("http", "https") || leadsOut(request.url.host)) return null
            return WebResourceResponse("text/plain", "utf-8", 403, "Not public", emptyMap(), ByteArrayInputStream(ByteArray(0)))
        }

        /** No other app opens from here. */
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = request.url.scheme !in listOf("http", "https")

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail) = true
    }

    /** `script` gives the address, the title, the text and the links of the page. Not on the main thread. */
    @SuppressLint("SetJavaScriptEnabled")
    fun read(context: Context, url: String, script: String): JSONObject {
        val main = Handler(Looper.getMainLooper())
        val made = CompletableFuture<WebView>()
        main.post {
            runCatching {
                WebView(context).apply {
                    CookieManager.getInstance().setAcceptCookie(false)
                    settings.javaScriptEnabled = true
                    settings.cacheMode = WebSettings.LOAD_NO_CACHE
                    settings.allowFileAccess = false
                    settings.allowContentAccess = false
                    settings.blockNetworkImage = true
                    settings.setGeolocationEnabled(false)
                    webViewClient = Client
                    // Some pages write their text only when they have a size.
                    measure(View.MeasureSpec.makeMeasureSpec(1080, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(2400, View.MeasureSpec.EXACTLY))
                    layout(0, 0, 1080, 2400)
                    loadUrl(url)
                }
            }.fold(made::complete, made::completeExceptionally)
        }
        val view = made.get(5, TimeUnit.SECONDS)
        try {
            val end = System.currentTimeMillis() + LIMIT
            var page = JSONObject()
            var same = 0
            while (System.currentTimeMillis() < end) {
                Thread.sleep(250)
                val answer = CompletableFuture<String>()
                main.post { view.evaluateJavascript(script, answer::complete) }
                val now = runCatching { JSONObject(answer.get(2, TimeUnit.SECONDS)) }.getOrNull() ?: continue
                if (now.optString("url") == "about:blank") continue
                // Many pages write their text after they load, so wait until it stays the same.
                same = if (now.optInt("length") == page.optInt("length", -1)) same + 1 else 0
                page = now
                if (now.optBoolean("done") && same >= (if (now.optInt("length") > 300) 2 else 8)) break
            }
            if (page.optInt("length") == 0) throw Hands.Refused("The website did not open or has no text.")
            return page
        } finally {
            main.post(view::destroy)
        }
    }
}
