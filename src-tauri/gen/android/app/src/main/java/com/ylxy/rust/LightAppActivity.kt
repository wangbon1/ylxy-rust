package com.ylxy.rust

import android.annotation.SuppressLint
import android.app.DownloadManager
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.os.Environment
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.URLUtil
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONArray
import org.json.JSONObject

/**
 * Clean System WebView container for campus light-apps (replaces legacy Tencent X5).
 *
 * Security invariants:
 * 1. Consumes a single-use `launchToken` directly from Rust memory via JNI (zero cookies in JS).
 * 2. Validates URL scheme, normalized host, port, and cleartext policy BEFORE cookie injection,
 *    initial `loadUrl`, every subsequent navigation, and every download.
 */
class LightAppActivity : AppCompatActivity() {

    private lateinit var webView: WebView
    private lateinit var titleView: TextView
    private lateinit var progressBar: ProgressBar
    private val allowedHosts = mutableSetOf(
        "cas.yulinu.edu.cn",
        "newportal.yulinu.edu.cn",
        "jwxt.yulinu.edu.cn",
        "ywtb.yulinu.edu.cn",
        "yjsgl.yulinu.edu.cn",
        "jwc.yulinu.edu.cn",
        "idp.yulinu.edu.cn",
        "yulinu.edu.cn",
        "ydxy.ly-sky.com",
        "ly-sky.com",
        "59.75.98.24",
        "59.75.98.3"
    )
    private val cleartextAllowedHosts = setOf(
        "newportal.yulinu.edu.cn",
        "jwxt.yulinu.edu.cn",
        "ywtb.yulinu.edu.cn",
        "yjsgl.yulinu.edu.cn",
        "59.75.98.24",
        "59.75.98.3"
    )
    private val allowedPorts = setOf(-1, 80, 443, 4106, 5206, 8080, 8098)

    private external fun nativeConsumeLightAppLaunch(token: String): String

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val token = intent.getStringExtra(EXTRA_LAUNCH_TOKEN) ?: ""
        val payloadStr = if (token.isNotBlank()) nativeConsumeLightAppLaunch(token) else ""
        if (payloadStr.isBlank()) {
            Toast.makeText(this, "启动令牌无效或已过期", Toast.LENGTH_SHORT).show()
            finish()
            return
        }

        val payload = try {
            JSONObject(payloadStr)
        } catch (_: Exception) {
            Toast.makeText(this, "轻应用参数解析失败", Toast.LENGTH_SHORT).show()
            finish()
            return
        }

        val targetUrl = payload.optString("url", "")
        val pageTitle = payload.optString("title", "校园轻应用")
        val cookiesArr = payload.optJSONArray("cookies") ?: JSONArray()
        val hostsArr = payload.optJSONArray("allowedHosts") ?: JSONArray()
        parseAllowedHosts(hostsArr)

        val targetUri = Uri.parse(targetUrl)
        if (!isAllowedUri(targetUri)) {
            Toast.makeText(this, "目标地址不在校园安全白名单内", Toast.LENGTH_SHORT).show()
            finish()
            return
        }

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            setBackgroundColor(Color.WHITE)
        }

        val toolbarPadH = dp(12)
        val toolbarPadV = dp(10)
        val toolbar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.parseColor("#0E7C7B"))
            setPadding(toolbarPadH, toolbarPadV, toolbarPadH, toolbarPadV)
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            )
        }

        ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
            val sys = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
            )
            val nav = insets.getInsets(WindowInsetsCompat.Type.navigationBars())
            toolbar.setPadding(
                toolbarPadH + sys.left,
                toolbarPadV + sys.top,
                toolbarPadH + sys.right,
                toolbarPadV
            )
            v.setPadding(0, 0, 0, nav.bottom)
            insets
        }

        val closeBtn = TextView(this).apply {
            text = "✕"
            textSize = 18f
            setTextColor(Color.WHITE)
            setPadding(dp(6), dp(4), dp(12), dp(4))
            setOnClickListener { finish() }
        }

        titleView = TextView(this).apply {
            text = pageTitle
            textSize = 15f
            setTextColor(Color.WHITE)
            maxLines = 1
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }

        val reloadBtn = TextView(this).apply {
            text = "↻"
            textSize = 18f
            setTextColor(Color.WHITE)
            setPadding(dp(10), dp(4), dp(10), dp(4))
            setOnClickListener { webView.reload() }
        }

        val browserBtn = TextView(this).apply {
            text = "↗"
            textSize = 17f
            setTextColor(Color.WHITE)
            setPadding(dp(8), dp(4), dp(4), dp(4))
            setOnClickListener { openExternal(webView.url ?: targetUrl) }
        }

        toolbar.addView(closeBtn)
        toolbar.addView(titleView)
        toolbar.addView(reloadBtn)
        toolbar.addView(browserBtn)

        progressBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progressTintList = android.content.res.ColorStateList.valueOf(Color.parseColor("#39C5BB"))
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(3))
        }

        webView = WebView(this).apply {
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f)
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.useWideViewPort = true
            settings.loadWithOverviewMode = true
            settings.builtInZoomControls = true
            settings.displayZoomControls = false
            settings.mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE

            webChromeClient = object : WebChromeClient() {
                override fun onProgressChanged(view: WebView?, newProgress: Int) {
                    progressBar.visibility = if (newProgress in 1..99) View.VISIBLE else View.GONE
                    progressBar.progress = newProgress
                }

                override fun onReceivedTitle(view: WebView?, title: String?) {
                    if (!title.isNullOrBlank()) titleView.text = title
                }
            }

            webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                    val uri = request?.url ?: return true
                    if (!isAllowedUri(uri)) {
                        val scheme = uri.scheme?.lowercase() ?: ""
                        if (scheme == "http" || scheme == "https") {
                            Toast.makeText(this@LightAppActivity, "外部链接已在系统浏览器打开", Toast.LENGTH_SHORT).show()
                            openExternal(uri.toString())
                        }
                        return true
                    }
                    return false
                }
            }

            setDownloadListener { url, userAgent, contentDisposition, mimetype, _ ->
                val uri = Uri.parse(url)
                if (!isAllowedUri(uri)) {
                    openExternal(url)
                    return@setDownloadListener
                }
                try {
                    val request = DownloadManager.Request(uri).apply {
                        setMimeType(mimetype)
                        addRequestHeader("User-Agent", userAgent)
                        val cookie = CookieManager.getInstance().getCookie(url)
                        if (!cookie.isNullOrEmpty()) addRequestHeader("Cookie", cookie)
                        val fileName = URLUtil.guessFileName(url, contentDisposition, mimetype)
                        setTitle(fileName)
                        setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                        setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, fileName)
                    }
                    val dm = getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager
                    dm.enqueue(request)
                    Toast.makeText(this@LightAppActivity, "已加入系统下载队列", Toast.LENGTH_SHORT).show()
                } catch (_: Exception) {
                    openExternal(url)
                }
            }
        }

        root.addView(toolbar)
        root.addView(progressBar)
        root.addView(webView)
        setContentView(root)
        ViewCompat.requestApplyInsets(root)

        injectCookies(targetUrl, targetUri, cookiesArr)
        webView.loadUrl(targetUrl)

        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (webView.canGoBack()) webView.goBack() else finish()
            }
        })
    }

    private fun injectCookies(targetUrl: String, targetUri: Uri, cookies: JSONArray) {
        try {
            val isHttps = targetUri.scheme?.lowercase() == "https"
            val cm = CookieManager.getInstance()
            cm.setAcceptCookie(true)
            cm.setAcceptThirdPartyCookies(webView, true)
            for (i in 0 until cookies.length()) {
                val obj = cookies.getJSONObject(i)
                val name = sanitizeCookieAttr(obj.optString("name"))
                val value = sanitizeCookieAttr(obj.optString("value"))
                val domain = sanitizeCookieAttr(obj.optString("domain"))
                val path = sanitizeCookieAttr(obj.optString("path", "/"))
                val secure = obj.optBoolean("secure", false)
                val httpOnly = obj.optBoolean("httpOnly", false)
                if (name.isEmpty()) continue
                if (secure && !isHttps) continue
                val sb = StringBuilder("$name=$value; Path=$path")
                if (domain.startsWith(".")) sb.append("; Domain=$domain")
                if (secure) sb.append("; Secure")
                if (httpOnly) sb.append("; HttpOnly")
                cm.setCookie(targetUrl, sb.toString())
            }
            cm.flush()
        } catch (_: Exception) {}
    }

    private fun parseAllowedHosts(arr: JSONArray) {
        for (i in 0 until arr.length()) {
            val h = arr.optString(i).lowercase().trim()
            if (h.isNotEmpty()) allowedHosts.add(h)
        }
    }

    private fun sanitizeCookieAttr(raw: String): String =
        raw.replace(";", "").replace("\r", "").replace("\n", "").trim()

    private fun isAllowedUri(uri: Uri): Boolean {
        val scheme = uri.scheme?.lowercase() ?: return false
        if (scheme != "http" && scheme != "https") return false
        if (!uri.userInfo.isNullOrEmpty()) return false
        val host = uri.host?.lowercase() ?: return false
        if (uri.port !in allowedPorts) return false
        val isIp = host.all { it.isDigit() || it == '.' } || host.contains(':')
        val hostOk = allowedHosts.any { allowed ->
            host == allowed || (!isIp && host.endsWith(".$allowed"))
        }
        if (!hostOk) return false
        if (scheme == "http" && host !in cleartextAllowedHosts) return false
        return true
    }

    private fun openExternal(url: String) {
        try {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
        } catch (_: Exception) {
            Toast.makeText(this, "无法打开外部浏览器", Toast.LENGTH_SHORT).show()
        }
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

    override fun onDestroy() {
        if (::webView.isInitialized) webView.destroy()
        super.onDestroy()
    }

    companion object {
        const val EXTRA_LAUNCH_TOKEN = "extra_launch_token"
        init {
            System.loadLibrary("ylxy_app_lib")
        }
    }
}
