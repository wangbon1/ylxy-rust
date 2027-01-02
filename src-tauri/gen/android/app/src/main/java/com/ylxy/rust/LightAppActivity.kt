package com.ylxy.rust

import android.annotation.SuppressLint
import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.net.http.SslError
import android.os.Bundle
import android.os.Environment
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.SslErrorHandler
import android.webkit.URLUtil
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.FrameLayout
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
 * 2. Dual-lane policy:
 *    - `"in_app"`: validates scheme, normalized host, port, and strict 6-host cleartext policy
 *      BEFORE cookie injection, initial `loadUrl`, every subsequent navigation, and download.
 *    - `"external"`: NEVER injects cookies and NEVER opens a WebView; validates non-private
 *      `http`/`https` URL (pure Kotlin zero-DNS IPv4/IPv6 parser) and delegates to system browser.
 * 3. SSL/TLS errors are ALWAYS cancelled (`handler.cancel()`) and surfaced with a visible error UI.
 */
class LightAppActivity : AppCompatActivity() {
    private val campus get() = CampusTheme.colors(this)

    private lateinit var webView: WebView
    private lateinit var titleView: TextView
    private lateinit var progressBar: ProgressBar
    private lateinit var errorOverlay: LinearLayout
    private lateinit var errorTitleView: TextView
    private lateinit var errorDetailView: TextView
    private var initialTargetUrl: String = ""
    private var lastFailedUrl: String? = null
    private var hadMainFrameError: Boolean = false
    private var lastVerifiedPortalUrl: String? = null
    private var lastVerifiedJwxtUrl: String? = null
    private var lastSyncedPortalKey: String? = null
    private var lastSyncedJwxtKey: String? = null

    private val allowedHosts = builtinCampusHosts.toMutableSet()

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

        val launchMode = payload.optString("launchMode", "in_app").lowercase().trim()
        val targetUrl = payload.optString("url", "")
        val pageTitle = payload.optString("title", "校园轻应用")
        val targetUri = Uri.parse(targetUrl)

        // Lane B fallback: zero cookie injection, zero WebView instantiation.
        if (launchMode == "external") {
            if (isValidExternalHttpUri(targetUri)) {
                val opened = openExternalBrowsable(targetUrl)
                if (opened) {
                    Toast.makeText(
                        this,
                        "外部/非白名单服务，已在系统浏览器打开（不携带校内 Cookie）",
                        Toast.LENGTH_SHORT
                    ).show()
                }
            } else {
                Toast.makeText(this, "目标外部地址不符合安全规范", Toast.LENGTH_SHORT).show()
            }
            finish()
            return
        }

        // Lane A: Trusted campus WebView container.
        initialTargetUrl = targetUrl
        val cookiesArr = payload.optJSONArray("cookies") ?: JSONArray()
        val hostsArr = payload.optJSONArray("allowedHosts") ?: JSONArray()
        parseAllowedHosts(hostsArr)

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
            setBackgroundColor(campus.surface)
        }

        val toolbarPadH = dp(12)
        val toolbarPadV = dp(10)
        val toolbar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(campus.primary)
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
            setTextColor(campus.text)
            setPadding(dp(6), dp(4), dp(12), dp(4))
            setOnClickListener { finish() }
        }

        titleView = TextView(this).apply {
            text = pageTitle
            textSize = 15f
            setTextColor(campus.text)
            maxLines = 1
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }

        val reloadBtn = TextView(this).apply {
            text = "↻"
            textSize = 18f
            setTextColor(campus.text)
            setPadding(dp(10), dp(4), dp(10), dp(4))
            setOnClickListener { retryLoad() }
        }

        val browserBtn = TextView(this).apply {
            text = "↗"
            textSize = 20f
            setTextColor(campus.text)
            setPadding(dp(8), dp(4), dp(4), dp(4))
            setOnClickListener { openExternalAnyHttp(lastFailedUrl ?: webView.url ?: targetUrl) }
        }

        toolbar.addView(closeBtn)
        toolbar.addView(titleView)
        toolbar.addView(reloadBtn)
        toolbar.addView(browserBtn)
        CampusTheme.toolbar(this, toolbar)

        progressBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progressTintList = android.content.res.ColorStateList.valueOf(campus.primary)
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(3))
        }

        val contentFrame = FrameLayout(this).apply {
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f)
        }

        webView = WebView(this).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.useWideViewPort = true
            settings.loadWithOverviewMode = true
            settings.builtInZoomControls = true
            settings.displayZoomControls = false
            settings.mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
            // Keep target="_blank" forms (POST) and window.open() in the main WebView to preserve HTTP method & body.
            settings.setSupportMultipleWindows(false)
            settings.javaScriptCanOpenWindowsAutomatically = true
            settings.userAgentString = sanitizeUserAgent(settings.userAgentString)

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
                override fun onPageStarted(
                    view: WebView?,
                    url: String?,
                    favicon: android.graphics.Bitmap?
                ) {
                    super.onPageStarted(view, url, favicon)
                    hadMainFrameError = false
                    lastFailedUrl = null
                    hideErrorOverlay()
                }

                override fun onPageFinished(view: WebView?, url: String?) {
                    super.onPageFinished(view, url)
                    if (!hadMainFrameError) {
                        hideErrorOverlay()
                        if (url != null) {
                            recordVerifiedSessionUrl(url)
                        }
                    }
                }

                override fun shouldOverrideUrlLoading(
                    view: WebView?,
                    request: WebResourceRequest?
                ): Boolean {
                    val uri = request?.url ?: return true
                    val isNonGet = request.method?.equals("GET", ignoreCase = true) == false
                    return handleNavigationUri(uri, isNonGet)
                }

                override fun onReceivedError(
                    view: WebView?,
                    request: WebResourceRequest?,
                    error: WebResourceError?
                ) {
                    super.onReceivedError(view, request, error)
                    if (request?.isForMainFrame != true) return
                    val failUrl = request.url?.toString() ?: initialTargetUrl
                    val reason = mapWebResourceError(error?.errorCode ?: 0, error?.description?.toString())
                    showErrorOverlay("页面加载失败", reason, failUrl)
                }

                override fun onReceivedHttpError(
                    view: WebView?,
                    request: WebResourceRequest?,
                    errorResponse: WebResourceResponse?
                ) {
                    super.onReceivedHttpError(view, request, errorResponse)
                    if (request?.isForMainFrame != true) return
                    val status = errorResponse?.statusCode ?: 0
                    if (status >= 400) {
                        val failUrl = request.url?.toString() ?: initialTargetUrl
                        showErrorOverlay(
                            "服务器返回错误 (HTTP $status)",
                            "目标服务暂不可用或访问受限，可重试或尝试在系统浏览器中打开。",
                            failUrl
                        )
                    }
                }

                override fun onReceivedSslError(
                    view: WebView?,
                    handler: SslErrorHandler?,
                    error: SslError?
                ) {
                    // Security invariant: NEVER bypass SSL/TLS verification.
                    handler?.cancel()
                    val failUrl = error?.url ?: view?.url ?: initialTargetUrl
                    val reason = mapSslError(error?.primaryError ?: -1)
                    showErrorOverlay("安全证书校验失败", reason, failUrl)
                }
            }

            setDownloadListener { url, userAgent, contentDisposition, mimetype, _ ->
                val uri = Uri.parse(url)
                if (!isAllowedUri(uri)) {
                    if (isValidExternalHttpUri(uri)) {
                        if (openExternalBrowsable(url)) {
                            Toast.makeText(
                                this@LightAppActivity,
                                "外部下载已在系统浏览器打开（不携带校内 Cookie）",
                                Toast.LENGTH_SHORT
                            ).show()
                        }
                    } else {
                        Toast.makeText(this@LightAppActivity, "已拦截不安全的下载链接", Toast.LENGTH_SHORT).show()
                    }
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
                    openExternalAnyHttp(url)
                }
            }
        }

        errorOverlay = buildErrorOverlay()

        contentFrame.addView(webView)
        contentFrame.addView(errorOverlay)

        root.addView(toolbar)
        root.addView(progressBar)
        root.addView(contentFrame)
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

    private fun buildErrorOverlay(): LinearLayout {
        val container = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setBackgroundColor(campus.surface)
            setPadding(dp(24), dp(24), dp(24), dp(24))
            visibility = View.GONE
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
        }

        errorTitleView = TextView(this).apply {
            text = "页面加载失败"
            textSize = 20f
            setTextColor(campus.text)
            gravity = Gravity.CENTER
            setPadding(0, 0, 0, dp(8))
        }

        errorDetailView = TextView(this).apply {
            text = ""
            textSize = 16f
            setTextColor(campus.muted)
            gravity = Gravity.CENTER
            setPadding(0, 0, 0, dp(20))
        }

        val btnRow = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
        }

        val retryBtn = Button(this).apply {
            text = "重试"
            setTextColor(campus.text)
            setBackgroundColor(campus.primary)
            setPadding(dp(20), dp(8), dp(20), dp(8))
            setOnClickListener { retryLoad() }
        }

        val externalBtn = Button(this).apply {
            text = "在系统浏览器打开"
            setTextColor(campus.primary)
            setBackgroundColor(campus.soft)
            setPadding(dp(16), dp(8), dp(16), dp(8))
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply {
                topMargin = dp(12)
            }
            setOnClickListener {
                openExternalAnyHttp(lastFailedUrl ?: webView.url ?: initialTargetUrl)
            }
        }

        CampusTheme.action(retryBtn, true)
        CampusTheme.action(externalBtn, false)
        btnRow.addView(retryBtn)
        btnRow.addView(externalBtn)
        container.addView(errorTitleView)
        container.addView(errorDetailView)
        container.addView(btnRow)
        return container
    }

    private fun showErrorOverlay(title: String, detail: String, url: String) {
        hadMainFrameError = true
        lastFailedUrl = url
        runOnUiThread {
            if (!::errorOverlay.isInitialized) return@runOnUiThread
            errorTitleView.text = title
            errorDetailView.text = detail
            errorOverlay.visibility = View.VISIBLE
        }
    }

    private fun hideErrorOverlay() {
        runOnUiThread {
            if (::errorOverlay.isInitialized) {
                errorOverlay.visibility = View.GONE
            }
        }
    }

    private fun retryLoad() {
        val target = lastFailedUrl ?: webView.url ?: initialTargetUrl
        hadMainFrameError = false
        hideErrorOverlay()
        if (target.isNotBlank()) {
            val uri = Uri.parse(target)
            if (isAllowedUri(uri)) {
                webView.loadUrl(target)
            } else {
                webView.reload()
            }
        } else {
            webView.reload()
        }
    }

    private fun handleNavigationUri(uri: Uri, isNonGet: Boolean): Boolean {
        if (isAllowedUri(uri)) {
            return false
        }
        val scheme = uri.scheme?.lowercase() ?: ""
        return when {
            scheme == "http" || scheme == "https" -> {
                if (isNonGet) {
                    // Never forward a campus POST form body to an untrusted/external host.
                    Toast.makeText(
                        this,
                        "已阻止向外部域名提交表单（不携带校内 Cookie）",
                        Toast.LENGTH_SHORT
                    ).show()
                } else if (isValidExternalHttpUri(uri)) {
                    if (openExternalBrowsable(uri.toString())) {
                        Toast.makeText(
                            this,
                            "外部链接已在系统浏览器打开（不携带校内 Cookie）",
                            Toast.LENGTH_SHORT
                        ).show()
                    }
                } else {
                    Toast.makeText(this, "已拦截不安全的外部链接", Toast.LENGTH_SHORT).show()
                }
                true
            }
            scheme == "tel" || scheme == "mailto" -> {
                try {
                    startActivity(Intent(Intent.ACTION_VIEW, uri))
                } catch (_: Exception) {
                    Toast.makeText(this, "未找到可处理该链接的应用", Toast.LENGTH_SHORT).show()
                }
                true
            }
            else -> {
                Toast.makeText(this, "不支持的链接协议，请在系统浏览器中查看", Toast.LENGTH_SHORT).show()
                true
            }
        }
    }

    private fun mapSslError(code: Int): String = when (code) {
        SslError.SSL_EXPIRED -> "该站点 SSL 证书已过期，已阻止不安全连接。"
        SslError.SSL_IDMISMATCH -> "该站点 SSL 证书与域名不匹配，已阻止不安全连接。"
        SslError.SSL_NOTYETVALID -> "该站点 SSL 证书尚未生效，已阻止不安全连接。"
        SslError.SSL_UNTRUSTED -> "该站点 SSL 证书不受系统信任或证书链不完整，已阻止不安全连接。"
        else -> "SSL/TLS 安全连接校验失败，已阻止不安全连接。"
    }

    private fun mapWebResourceError(code: Int, rawDesc: String?): String {
        val desc = rawDesc?.trim().orEmpty()
        return when {
            desc.contains("ERR_CLEARTEXT_NOT_PERMITTED", ignoreCase = true) ->
                "系统安全策略阻止了非授权的明文 HTTP 请求。"
            code == WebViewClient.ERROR_HOST_LOOKUP ->
                "无法解析服务器域名（若为校内内网服务，请先连接校园网或 VPN）。"
            code == WebViewClient.ERROR_CONNECT ->
                "无法连接到目标服务器（请检查校园网连接或服务状态）。"
            code == WebViewClient.ERROR_TIMEOUT ->
                "连接超时，请检查网络后重试。"
            code == WebViewClient.ERROR_FAILED_SSL_HANDSHAKE ->
                "TLS 安全握手失败，可尝试在系统浏览器中打开。"
            desc.isNotEmpty() -> "网络加载异常：$desc"
            else -> "页面暂时无法加载，请重试或尝试在系统浏览器打开。"
        }
    }

    private fun sanitizeUserAgent(rawUa: String?): String {
        val base = rawUa ?: return ""
        return base.replace("; wv", "").replace(Regex("\\s{2,}"), " ").trim()
    }

    private fun injectCookies(targetUrl: String, targetUri: Uri, cookies: JSONArray) {
        try {
            val isHttps = targetUri.scheme?.lowercase() == "https"
            val host = targetUri.host ?: return
            val portSuffix = if (targetUri.port > 0) ":${targetUri.port}" else ""
            val origin = "${targetUri.scheme?.lowercase()}://$host$portSuffix"
            val cm = CookieManager.getInstance()
            cm.setAcceptCookie(true)
            cm.setAcceptThirdPartyCookies(webView, true)
            for (i in 0 until cookies.length()) {
                val obj = cookies.getJSONObject(i)
                val name = sanitizeCookieAttr(obj.optString("name"))
                val value = sanitizeCookieAttr(obj.optString("value"))
                val domain = sanitizeCookieAttr(obj.optString("domain"))
                val rawPath = sanitizeCookieAttr(obj.optString("path", "/"))
                val path = when {
                    rawPath.isEmpty() -> "/"
                    rawPath.startsWith("/") -> rawPath
                    else -> "/$rawPath"
                }
                val secure = obj.optBoolean("secure", false)
                val httpOnly = obj.optBoolean("httpOnly", false)
                if (name.isEmpty()) continue
                if (secure && !isHttps) continue
                val sb = StringBuilder("$name=$value; Path=$path")
                if (domain.startsWith(".")) sb.append("; Domain=$domain")
                if (secure) sb.append("; Secure")
                if (httpOnly) sb.append("; HttpOnly")
                val scopedTarget = if (path == "/") targetUrl else "$origin$path"
                cm.setCookie(scopedTarget, sb.toString())
            }
            cm.flush()
        } catch (_: Exception) {}
    }

    private fun recordVerifiedSessionUrl(rawUrl: String) {
        val uri = try { Uri.parse(rawUrl) } catch (_: Exception) { return }
        val scheme = uri.scheme?.lowercase() ?: return
        if (scheme != "http" && scheme != "https") return
        if (!uri.userInfo.isNullOrEmpty()) return
        val host = uri.host?.lowercase() ?: return
        val path = (uri.path ?: "").lowercase()
        val isLoginPath = path.contains("/lyuapserver/login")
            || path.contains("/cas/login")
            || path.endsWith("/login")
            || path.startsWith("/auth")
            || path.startsWith("/shiro-cas")
        when {
            host == "newportal.yulinu.edu.cn" && !isLoginPath -> {
                lastVerifiedPortalUrl = rawUrl
            }
            host == "jwxt.yulinu.edu.cn"
                && path.startsWith("/jwglxt/")
                && !path.contains("login_slogin")
                && !path.contains("/login")
                && !path.contains("/sso/lyiotlogin") -> {
                lastVerifiedJwxtUrl = rawUrl
            }
        }
    }

    private fun mergeCookieHeaders(vararg headers: String?): String {
        val map = LinkedHashMap<String, String>()
        for (header in headers) {
            if (header.isNullOrBlank()) continue
            for (part in header.split(';')) {
                val trimmed = part.trim()
                if (trimmed.isEmpty()) continue
                val eq = trimmed.indexOf('=')
                if (eq <= 0) continue
                val name = trimmed.substring(0, eq).trim()
                val value = trimmed.substring(eq + 1).trim()
                if (name.isNotEmpty()) {
                    map[name] = value
                }
            }
        }
        return map.entries.joinToString("; ") { "${it.key}=${it.value}" }
    }

    private fun syncVisitedCookiesToRust() {
        val portalUrl = lastVerifiedPortalUrl
        val jwxtUrl = lastVerifiedJwxtUrl
        if (portalUrl == null && jwxtUrl == null) return

        val pending = ArrayList<Pair<String, String>>(2)
        try {
            val cm = CookieManager.getInstance()
            if (portalUrl != null) {
                val mergedPortal = mergeCookieHeaders(
                    cm.getCookie("http://newportal.yulinu.edu.cn:4106/"),
                    cm.getCookie(portalUrl)
                )
                if (mergedPortal.isNotBlank()) {
                    val key = "$portalUrl|$mergedPortal"
                    if (key != lastSyncedPortalKey) {
                        lastSyncedPortalKey = key
                        pending.add(portalUrl to mergedPortal)
                    }
                }
            }
            if (jwxtUrl != null) {
                // Order matters: root `/` first, `/jwglxt/` second, exact page URL last so fresh `/jwglxt` JSESSIONID wins.
                val mergedJwxt = mergeCookieHeaders(
                    cm.getCookie("http://jwxt.yulinu.edu.cn/"),
                    cm.getCookie("http://jwxt.yulinu.edu.cn/jwglxt/"),
                    cm.getCookie(jwxtUrl)
                )
                if (mergedJwxt.isNotBlank()) {
                    val key = "$jwxtUrl|$mergedJwxt"
                    if (key != lastSyncedJwxtKey) {
                        lastSyncedJwxtKey = key
                        pending.add(jwxtUrl to mergedJwxt)
                    }
                }
            }
        } catch (_: Throwable) {
            return
        }

        if (pending.isEmpty()) return
        // Capture only plain immutable Strings so background flush/JNI never retains Activity/WebView.
        val snapshot = pending.toList()
        Thread {
            try {
                CookieManager.getInstance().flush()
            } catch (_: Throwable) {}
            for ((url, cookieHeader) in snapshot) {
                try {
                    nativeRefreshHostCookies(url, cookieHeader)
                } catch (_: Throwable) {}
            }
        }.apply {
            isDaemon = true
            start()
        }
    }

    private fun parseAllowedHosts(arr: JSONArray) {
        // Defense in depth: never widen allowedHosts beyond immutable built-in campus anchors.
        for (i in 0 until arr.length()) {
            val h = arr.optString(i).lowercase().trim().trimEnd('.')
            if (h.isNotEmpty() && hostMatchesSet(h, builtinCampusHosts)) {
                allowedHosts.add(h)
            }
        }
    }

    private fun sanitizeCookieAttr(raw: String): String =
        raw.replace(";", "").replace("\r", "").replace("\n", "").trim()

    private fun isAllowedUri(uri: Uri): Boolean {
        val scheme = uri.scheme?.lowercase() ?: return false
        if (scheme != "http" && scheme != "https") return false
        if (!uri.userInfo.isNullOrEmpty()) return false
        val host = uri.host?.lowercase()?.trim()?.trimEnd('.') ?: return false
        if (host.isEmpty()) return false
        if (!isAllowedPort(uri.port)) return false
        if (!hostMatchesSet(host, allowedHosts)) return false
        if (scheme == "http") {
            if (hostMatchesSet(host, httpsOnlyAuthHosts)) return false
            if (host !in cleartextAllowedHosts) return false
        }
        return true
    }

    private fun openExternalBrowsable(url: String): Boolean {
        val uri = try { Uri.parse(url) } catch (_: Exception) { return false }
        if (!isValidExternalHttpUri(uri)) {
            Toast.makeText(this, "已拦截不安全的外部链接", Toast.LENGTH_SHORT).show()
            return false
        }
        return try {
            val intent = Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE)
            startActivity(intent)
            true
        } catch (_: ActivityNotFoundException) {
            Toast.makeText(this, "未找到可用的系统浏览器", Toast.LENGTH_SHORT).show()
            false
        } catch (_: Exception) {
            Toast.makeText(this, "无法打开外部浏览器", Toast.LENGTH_SHORT).show()
            false
        }
    }

    private fun openExternalAnyHttp(url: String): Boolean {
        val uri = try { Uri.parse(url) } catch (_: Exception) { return false }
        if (!isAllowedUri(uri) && !isValidExternalHttpUri(uri)) {
            Toast.makeText(this, "已拦截不安全的外部链接", Toast.LENGTH_SHORT).show()
            return false
        }
        return try {
            val intent = Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE)
            startActivity(intent)
            true
        } catch (_: ActivityNotFoundException) {
            Toast.makeText(this, "未找到可用的系统浏览器", Toast.LENGTH_SHORT).show()
            false
        } catch (_: Exception) {
            Toast.makeText(this, "无法打开外部浏览器", Toast.LENGTH_SHORT).show()
            false
        }
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

    override fun onPause() {
        syncVisitedCookiesToRust()
        super.onPause()
    }

    override fun onDestroy() {
        syncVisitedCookiesToRust()
        if (::webView.isInitialized) webView.destroy()
        super.onDestroy()
    }

    companion object {
        const val EXTRA_LAUNCH_TOKEN = "extra_launch_token"

        private val builtinCampusHosts = setOf(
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
        private val httpsOnlyAuthHosts = setOf(
            "cas.yulinu.edu.cn",
            "idp.yulinu.edu.cn"
        )

        init {
            System.loadLibrary("ylxy_app_lib")
        }

        @JvmStatic
        external fun nativeConsumeLightAppLaunch(token: String): String

        @JvmStatic
        external fun nativeRefreshHostCookies(pageUrl: String, cookieHeader: String): Int

        private fun isAllowedPort(port: Int): Boolean =
            port == -1 || port == 80 || port == 443 || port in 1024..65535

        private fun hostMatchesSet(host: String, anchors: Set<String>): Boolean {
            val h = host.trim().lowercase().trimEnd('.')
            if (h.isEmpty()) return false
            val isIp = h.all { it.isDigit() || it == '.' } || h.contains(':')
            return anchors.any { allowed ->
                h == allowed || (!isIp && h.endsWith(".$allowed"))
            }
        }

        fun isValidExternalHttpUri(uri: Uri): Boolean {
            val scheme = uri.scheme?.lowercase() ?: return false
            if (scheme != "http" && scheme != "https") return false
            if (!uri.userInfo.isNullOrEmpty()) return false
            val host = uri.host?.lowercase()?.trim()?.trimEnd('.') ?: return false
            if (host.isEmpty()) return false
            if (scheme == "http" && hostMatchesSet(host, httpsOnlyAuthHosts)) return false
            return !isPrivateOrLoopbackHost(host)
        }

        // Used only after Rust consumes a registered application's external launch token.
        // Never used for WebView navigation or cookie injection.
        fun isValidRegisteredLanUri(uri: Uri): Boolean {
            val scheme = uri.scheme?.lowercase() ?: return false
            if (scheme != "http" && scheme != "https") return false
            if (uri.userInfo != null) return false
            if (!isAllowedPort(uri.port)) return false
            val host = uri.host ?: return false
            val octets = parseIpv4Bytes(host) ?: return false
            if (octets.joinToString(".") != host) return false
            val a = octets[0]
            val b = octets[1]
            return a == 10 || (a == 172 && b in 16..31) || (a == 192 && b == 168)
        }
        private fun isPrivateOrLoopbackHost(rawHost: String): Boolean {
            val host = rawHost.removePrefix("[").removeSuffix("]").trim().lowercase().trimEnd('.')
                .substringBefore('%')
            if (host.isEmpty()) return true
            if (host == "localhost" || host.endsWith(".localhost") || host == "local" || host.endsWith(".local")) {
                return true
            }

            val ipv4 = parseIpv4Bytes(host)
            if (ipv4 != null) return isPrivateIpv4Bytes(ipv4[0], ipv4[1], ipv4[2], ipv4[3])

            if (host.contains(':')) {
                val ipv6 = parseIpv6Bytes(host) ?: return true // Fail closed on malformed IPv6 literal.
                return isPrivateIpv6Bytes(ipv6)
            }
            return false
        }

        /** Pure-Kotlin zero-DNS IPv4 parser returning 4 unsigned octets (0..255). */
        private fun parseIpv4Bytes(host: String): IntArray? {
            val parts = host.split('.')
            if (parts.size != 4) return null
            val out = IntArray(4)
            for (i in 0..3) {
                val p = parts[i]
                if (p.isEmpty() || p.length > 3 || !p.all { it.isDigit() }) return null
                val v = p.toIntOrNull() ?: return null
                if (v !in 0..255) return null
                out[i] = v
            }
            return out
        }

        /** Pure-Kotlin zero-DNS RFC 4291 IPv6 parser returning 16 unsigned bytes (0..255). */
        private fun parseIpv6Bytes(raw: String): IntArray? {
            if (raw.isEmpty()) return null
            val doubleColonParts = raw.split("::")
            if (doubleColonParts.size > 2) return null

            val leftBytes = if (doubleColonParts[0].isEmpty()) {
                emptyList()
            } else {
                parseIpv6Side(doubleColonParts[0], allowTrailingIpv4 = doubleColonParts.size == 1) ?: return null
            }

            val rightBytes = if (doubleColonParts.size == 2 && doubleColonParts[1].isNotEmpty()) {
                parseIpv6Side(doubleColonParts[1], allowTrailingIpv4 = true) ?: return null
            } else {
                emptyList()
            }

            val total = leftBytes.size + rightBytes.size
            if (doubleColonParts.size == 2) {
                if (total >= 16) return null
            } else {
                if (total != 16) return null
            }

            val out = IntArray(16)
            for (i in leftBytes.indices) out[i] = leftBytes[i]
            val rightOffset = 16 - rightBytes.size
            for (i in rightBytes.indices) out[rightOffset + i] = rightBytes[i]
            return out
        }

        private fun parseIpv6Side(side: String, allowTrailingIpv4: Boolean): List<Int>? {
            val tokens = side.split(':')
            val bytes = ArrayList<Int>(tokens.size * 2)
            for (i in tokens.indices) {
                val tok = tokens[i]
                if (tok.isEmpty()) return null
                if (tok.contains('.')) {
                    if (!allowTrailingIpv4 || i != tokens.lastIndex) return null
                    val v4 = parseIpv4Bytes(tok) ?: return null
                    for (octet in v4) bytes.add(octet)
                } else {
                    if (tok.length > 4) return null
                    val value = tok.toIntOrNull(16) ?: return null
                    if (value !in 0..0xffff) return null
                    bytes.add((value ushr 8) and 0xff)
                    bytes.add(value and 0xff)
                }
            }
            return bytes
        }

        private fun isPrivateIpv4Bytes(a: Int, b: Int, c: Int, d: Int): Boolean {
            return a == 0                              // 0.0.0.0/8 (unspecified)
                || a == 10                             // 10.0.0.0/8 (RFC1918)
                || (a == 100 && b in 64..127)          // 100.64.0.0/10 (CGNAT)
                || a == 127                            // 127.0.0.0/8 (loopback)
                || (a == 169 && b == 254)              // 169.254.0.0/16 (link-local)
                || (a == 172 && b in 16..31)           // 172.16.0.0/12 (RFC1918)
                || (a == 192 && b == 168)              // 192.168.0.0/16 (RFC1918)
                || a in 224..239                       // 224.0.0.0/4 (multicast)
                || a >= 240                            // 240.0.0.0/4 (reserved + 255.255.255.255 broadcast)
        }

        private fun isPrivateIpv6Bytes(b: IntArray): Boolean {
            val first12Zero = (0..11).all { b[it] == 0 }
            val first15Zero = first12Zero && b[12] == 0 && b[13] == 0 && b[14] == 0
            // :: (all zero) and ::1 (loopback)
            if (first15Zero && (b[15] == 0 || b[15] == 1)) return true
            // ::ffff:0:0/96 (IPv4-mapped IPv6 — covers BOTH ::ffff:127.0.0.1 AND ::ffff:7f00:1)
            val isV4Mapped = (0..9).all { b[it] == 0 } && b[10] == 0xff && b[11] == 0xff
            if (isV4Mapped) return isPrivateIpv4Bytes(b[12], b[13], b[14], b[15])
            // ::/96 (deprecated IPv4-compatible IPv6 — covers ::127.0.0.1 AND ::7f00:1)
            if (first12Zero) return isPrivateIpv4Bytes(b[12], b[13], b[14], b[15])
            // fc00::/7 (ULA)
            if ((b[0] and 0xfe) == 0xfc) return true
            // fe80::/10 (link-local)
            if (b[0] == 0xfe && (b[1] and 0xc0) == 0x80) return true
            // ff00::/8 (multicast)
            if (b[0] == 0xff) return true
            return false
        }
    }
}
