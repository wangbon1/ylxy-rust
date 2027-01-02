package com.ylxy.rust

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

/**
 * Clean fallback WebView for manual CAS login / captcha verification.
 * Strictly validates scheme, exact host, and post-login path (prevents query-string spoofing).
 *
 * Two-stage session capture:
 * 1. Capture `newportal.yulinu.edu.cn` cookies after CAS login completes.
 * 2. Reuse the same WebView (sharing BoringSSL + CAS TGC) to visit `jwxt.yulinu.edu.cn/sso/lyiotlogin`
 *    and capture `/jwglxt/` cookies (with a 10s timeout so login never hangs).
 */
class AuthWebViewActivity : AppCompatActivity() {
    private val campus get() = CampusTheme.colors(this)

    private lateinit var webView: WebView
    private lateinit var titleView: TextView
    private var completed = false
    private var portalCaptured = false
    private var visitedJwxtThisSession = false
    private var portalUrl = ""
    private var portalCookies = ""
    private val handler = Handler(Looper.getMainLooper())
    private var jwxtTimeoutRunnable: Runnable? = null

    private val loginUrl = "http://newportal.yulinu.edu.cn:4106/auth?service=http%3A%2F%2Fnewportal.yulinu.edu.cn%3A4106%2F"
    private val jwxtSsoUrl = "http://jwxt.yulinu.edu.cn/sso/lyiotlogin"
    private val trustedPortalHosts = setOf("newportal.yulinu.edu.cn", "jwc.yulinu.edu.cn", "ydxy.ly-sky.com")

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            setBackgroundColor(campus.surface)
        }

        val barPadH = dp(12)
        val barPadV = dp(10)
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(campus.surface)
            setPadding(barPadH, barPadV, barPadH, barPadV)
        }

        ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
            val sys = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
            )
            bar.setPadding(
                barPadH + sys.left,
                barPadV + sys.top,
                barPadH + sys.right,
                barPadV
            )
            v.setPadding(0, 0, 0, sys.bottom)
            insets
        }

        val cancelBtn = TextView(this).apply {
            text = "取消"
            textSize = 14f
            setTextColor(campus.text)
            setPadding(dp(4), dp(4), dp(12), dp(4))
            setOnClickListener { finish() }
        }

        titleView = TextView(this).apply {
            text = "请本人完成榆林大学统一身份认证"
            textSize = 14f
            setTextColor(campus.text)
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }

        val switchAccountBtn = TextView(this).apply {
            text = "切换账号"
            textSize = 13f
            setTextColor(campus.warning)
            setPadding(dp(8), dp(4), dp(8), dp(4))
            setOnClickListener { clearCookiesAndReloadFreshLogin() }
        }

        val doneBtn = TextView(this).apply {
            text = "验证完成"
            textSize = 14f
            setTextColor(campus.primary)
            setPadding(dp(8), dp(4), dp(4), dp(4))
            setOnClickListener {
                val cur = webView.url ?: ""
                if (portalCaptured && isVerifiedJwxtPostLogin(cur)) {
                    captureJwxtAndFinish(cur)
                } else if (!portalCaptured && isVerifiedPostLogin(cur)) {
                    capturePortalAndStartJwxt(cur)
                } else if (portalCaptured) {
                    Toast.makeText(this@AuthWebViewActivity, "正在同步正方教务会话，请稍候...", Toast.LENGTH_SHORT).show()
                } else {
                    Toast.makeText(this@AuthWebViewActivity, "尚未进入校内门户，请先完成登录", Toast.LENGTH_SHORT).show()
                }
            }
        }

        bar.addView(cancelBtn)
        bar.addView(titleView)
        bar.addView(switchAccountBtn)
        bar.addView(doneBtn)
        CampusTheme.toolbar(this, bar)

        webView = WebView(this).apply {
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f)
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true

            webViewClient = object : WebViewClient() {
                override fun onPageCommitVisible(view: WebView?, url: String?) {
                    super.onPageCommitVisible(view, url)
                    if (url == null || completed) return
                    if (portalCaptured && isVerifiedJwxtPostLogin(url)) {
                        visitedJwxtThisSession = true
                        if (hasJwxtSessionCookie(url)) {
                            captureJwxtAndFinish(url)
                        }
                    }
                }

                override fun onPageFinished(view: WebView?, url: String?) {
                    super.onPageFinished(view, url)
                    if (url == null || completed) return
                    if (!portalCaptured && isVerifiedPostLogin(url)) {
                        capturePortalAndStartJwxt(url)
                    } else if (portalCaptured && isVerifiedJwxtPostLogin(url)) {
                        visitedJwxtThisSession = true
                        captureJwxtAndFinish(url)
                    }
                }

                override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                    val uri = request?.url ?: return true
                    val scheme = uri.scheme?.lowercase() ?: return true
                    return scheme != "http" && scheme != "https"
                }
            }
        }

        root.addView(bar)
        root.addView(webView)
        setContentView(root)
        ViewCompat.requestApplyInsets(root)
        val forceFresh = intent.getBooleanExtra(EXTRA_FORCE_FRESH_LOGIN, false)
        if (forceFresh) {
            // Explicit fresh login requested: wipe prior account's WebView cookies (incl. CAS TGC).
            clearCookiesAndReloadFreshLogin()
        } else {
            // Preserve CAS TGC so routine session renewal auto-completes without re-entering credentials.
            webView.loadUrl(loginUrl)
        }
    }

    private fun clearCookiesAndReloadFreshLogin() {
        jwxtTimeoutRunnable?.let { handler.removeCallbacks(it) }
        jwxtTimeoutRunnable = null
        completed = false
        portalCaptured = false
        visitedJwxtThisSession = false
        portalUrl = ""
        portalCookies = ""
        titleView.text = "请本人完成榆林大学统一身份认证"
        if (::webView.isInitialized) webView.stopLoading()
        val cm = CookieManager.getInstance()
        cm.removeAllCookies {
            cm.flush()
            if (!isFinishing && !isDestroyed && !completed && ::webView.isInitialized) {
                webView.loadUrl(loginUrl)
            }
        }
    }

    private fun isVerifiedPostLogin(rawUrl: String): Boolean {
        val uri = try { Uri.parse(rawUrl) } catch (_: Exception) { return false }
        val scheme = uri.scheme?.lowercase() ?: return false
        if (scheme != "http" && scheme != "https") return false
        if (!uri.userInfo.isNullOrEmpty()) return false
        val host = uri.host?.lowercase() ?: return false
        val path = (uri.path ?: "").lowercase()
        val hostMatched = trustedPortalHosts.any { host == it || host.endsWith(".$it") }
        val isLoginPath = path.contains("/lyuapserver/login")
            || path.contains("/cas/login")
            || path.endsWith("/login")
            || path.startsWith("/auth")
            || path.startsWith("/shiro-cas")
        return hostMatched && !isLoginPath
    }

    private fun isVerifiedJwxtPostLogin(rawUrl: String): Boolean {
        val uri = try { Uri.parse(rawUrl) } catch (_: Exception) { return false }
        val scheme = uri.scheme?.lowercase() ?: return false
        if (scheme != "http" && scheme != "https") return false
        if (!uri.userInfo.isNullOrEmpty()) return false
        val host = uri.host?.lowercase() ?: return false
        if (host != "jwxt.yulinu.edu.cn") return false
        val path = (uri.path ?: "").lowercase()
        if (!path.startsWith("/jwglxt/")) return false
        return !path.contains("login_slogin") && !path.contains("/login") && !path.contains("/sso/lyiotlogin")
    }

    private fun mergeCookies(vararg headers: String?): String {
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

    private fun hasJwxtSessionCookie(jwxtPageUrl: String? = null): Boolean {
        val cm = CookieManager.getInstance()
        val combined = listOfNotNull(
            cm.getCookie("http://jwxt.yulinu.edu.cn/jwglxt/"),
            jwxtPageUrl?.let { cm.getCookie(it) }
        ).joinToString(";")
        return combined.split(';').any { part ->
            val trimmed = part.trim()
            trimmed.startsWith("JSESSIONID=", ignoreCase = true) && trimmed.length > "JSESSIONID=".length
        }
    }

    private fun capturePortalAndStartJwxt(pageUrl: String) {
        if (completed || portalCaptured) return
        portalCaptured = true
        portalUrl = pageUrl
        val cm = CookieManager.getInstance()
        cm.flush()
        portalCookies = mergeCookies(
            cm.getCookie("http://newportal.yulinu.edu.cn:4106/"),
            cm.getCookie(pageUrl)
        )
        titleView.text = "正在同步正方教务会话..."
        val timeout = Runnable {
            if (completed) return@Runnable
            CookieManager.getInstance().flush()
            val cur = webView.url ?: ""
            // Only salvage JWXT cookies if this login session actually navigated into JWXT.
            when {
                visitedJwxtThisSession && isVerifiedJwxtPostLogin(cur) -> captureJwxtAndFinish(cur)
                visitedJwxtThisSession && hasJwxtSessionCookie(cur) -> captureJwxtAndFinish("http://jwxt.yulinu.edu.cn/jwglxt/")
                else -> finishWithBundle("", "")
            }
        }
        jwxtTimeoutRunnable = timeout
        handler.postDelayed(timeout, 10000L)
        webView.loadUrl(jwxtSsoUrl)
    }

    private fun captureJwxtAndFinish(jwxtPageUrl: String) {
        if (completed) return
        jwxtTimeoutRunnable?.let { handler.removeCallbacks(it) }
        jwxtTimeoutRunnable = null
        val cm = CookieManager.getInstance()
        cm.flush()
        // Order matters: root `/` first, `/jwglxt/` second, exact page URL last so fresh `/jwglxt` JSESSIONID wins.
        val mergedJwxt = mergeCookies(
            cm.getCookie("http://jwxt.yulinu.edu.cn/"),
            cm.getCookie("http://jwxt.yulinu.edu.cn/jwglxt/"),
            cm.getCookie(jwxtPageUrl)
        )
        finishWithBundle(jwxtPageUrl, mergedJwxt)
    }

    private fun finishWithBundle(jwxtUrl: String, jwxtCookieHeader: String) {
        if (completed) return
        completed = true
        jwxtTimeoutRunnable?.let { handler.removeCallbacks(it) }
        jwxtTimeoutRunnable = null
        val data = Intent().apply {
            putExtra(RESULT_PAGE_URL, portalUrl)
            putExtra(RESULT_COOKIE_HEADER, portalCookies)
            putExtra(RESULT_JWXT_URL, jwxtUrl)
            putExtra(RESULT_JWXT_COOKIE_HEADER, jwxtCookieHeader)
        }
        setResult(Activity.RESULT_OK, data)
        finish()
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

    override fun onDestroy() {
        jwxtTimeoutRunnable?.let { handler.removeCallbacks(it) }
        jwxtTimeoutRunnable = null
        webView.destroy()
        super.onDestroy()
    }

    companion object {
        const val EXTRA_FORCE_FRESH_LOGIN = "extra_force_fresh_login"
        const val RESULT_PAGE_URL = "result_page_url"
        const val RESULT_COOKIE_HEADER = "result_cookie_header"
        const val RESULT_JWXT_URL = "result_jwxt_url"
        const val RESULT_JWXT_COOKIE_HEADER = "result_jwxt_cookie_header"
    }
}
