package com.ylxy.rust

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONObject
import kotlin.math.ceil

class MainActivity : TauriActivity() {

    private var mainWebView: WebView? = null
    @Volatile private var safeTopDp: Int = 0
    @Volatile private var safeBottomDp: Int = 0

    private external fun nativeSetMasterKey(keyBytes: ByteArray, keyReset: Boolean, keyBackend: String)
    private external fun nativeStageAuthCookies(
        pageUrl: String,
        cookieHeader: String,
        jwxtUrl: String,
        jwxtCookieHeader: String
    ): String

    private val authLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        if (result.resultCode == Activity.RESULT_OK) {
            val pageUrl = result.data?.getStringExtra(AuthWebViewActivity.RESULT_PAGE_URL) ?: ""
            val cookieHeader = result.data?.getStringExtra(AuthWebViewActivity.RESULT_COOKIE_HEADER) ?: ""
            val jwxtUrl = result.data?.getStringExtra(AuthWebViewActivity.RESULT_JWXT_URL) ?: ""
            val jwxtCookieHeader = result.data?.getStringExtra(AuthWebViewActivity.RESULT_JWXT_COOKIE_HEADER) ?: ""
            val authToken = nativeStageAuthCookies(pageUrl, cookieHeader, jwxtUrl, jwxtCookieHeader)
            if (authToken.isNotEmpty()) {
                val tokenLit = JSONObject.quote(authToken)
                mainWebView?.post {
                    mainWebView?.evaluateJavascript(
                        "window.__onYlxyAuthToken && window.__onYlxyAuthToken($tokenLit);",
                        null
                    )
                }
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        // Inject hardware-backed AndroidKeyStore master key into Rust RAM BEFORE Tauri opens SQLite.
        val (masterKey, keyReset, keyBackend) = KeyStoreBridge.unwrapOrCreateMasterKey(applicationContext)
        nativeSetMasterKey(masterKey, keyReset, keyBackend)
        masterKey.fill(0)

        enableEdgeToEdge()
        super.onCreate(savedInstanceState)

        ViewCompat.setOnApplyWindowInsetsListener(window.decorView) { _, insets ->
            val sys = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
            )
            val rawDensity = resources.displayMetrics.density
            val density = if (rawDensity > 0f) rawDensity else 1f
            safeTopDp = ceil(sys.top / density).toInt()
            safeBottomDp = ceil(sys.bottom / density).toInt()
            dispatchSafeInsets()
            insets
        }
        ViewCompat.requestApplyInsets(window.decorView)
    }

    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        mainWebView = webView
        webView.addJavascriptInterface(YlxyAndroidBridge(), "YlxyAndroid")
        if (safeTopDp > 0 || safeBottomDp > 0) {
            dispatchSafeInsets()
        }
        window.decorView.post { ViewCompat.requestApplyInsets(window.decorView) }
    }

    private fun dispatchSafeInsets() {
        val top = safeTopDp
        val bottom = safeBottomDp
        mainWebView?.post {
            mainWebView?.evaluateJavascript(
                "window.__onYlxySafeInsets && window.__onYlxySafeInsets($top, $bottom);",
                null
            )
        }
    }

    /**
     * Minimal JS -> Native bridge:
     * - NEVER accepts arbitrary URLs, allowedHosts, or raw Cookie payloads from JavaScript.
     * - Light-App launches pass only a single-use opaque `launchToken` redeemed over JNI inside Rust.
     */
    inner class YlxyAndroidBridge {
        @JavascriptInterface
        fun getSafeInsetsJson(): String = """{"top":$safeTopDp,"bottom":$safeBottomDp}"""

        @JavascriptInterface
        fun openLightAppByToken(launchToken: String): String {
            if (launchToken.isBlank() || launchToken.length > 64) {
                return "error:启动令牌无效"
            }
            if (isFinishing || isDestroyed) {
                return "error:当前页面已关闭"
            }
            return try {
                val intent = Intent(this@MainActivity, LightAppActivity::class.java).apply {
                    putExtra(LightAppActivity.EXTRA_LAUNCH_TOKEN, launchToken)
                }
                startActivity(intent)
                "ok"
            } catch (_: Exception) {
                "error:无法启动应用页面"
            }
        }

        @JavascriptInterface
        fun openExternalByToken(launchToken: String): String {
            if (launchToken.isBlank() || launchToken.length > 64) {
                return "error:启动令牌无效"
            }
            if (isFinishing || isDestroyed) {
                return "error:当前页面已关闭"
            }
            val payloadStr = try {
                LightAppActivity.nativeConsumeLightAppLaunch(launchToken)
            } catch (_: Exception) {
                return "error:启动令牌校验失败"
            }
            if (payloadStr.isBlank()) {
                return "error:启动令牌无效或已过期"
            }
            val payload = try {
                JSONObject(payloadStr)
            } catch (_: Exception) {
                return "error:启动参数解析失败"
            }
            val launchMode = payload.optString("launchMode", "").lowercase().trim()
            if (launchMode != "external") {
                return "error:启动模式不匹配"
            }
            val targetUrl = payload.optString("url", "")
            val uri = try { Uri.parse(targetUrl) } catch (_: Exception) {
                return "error:目标外部地址无效"
            }
            if (!LightAppActivity.isValidExternalHttpUri(uri) && !LightAppActivity.isValidRegisteredLanUri(uri)) {
                return "error:目标外部地址不符合安全规范"
            }
            return try {
                val intent = Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE)
                startActivity(intent)
                "ok"
            } catch (_: ActivityNotFoundException) {
                "error:未找到可用的系统浏览器"
            } catch (_: Exception) {
                "error:无法打开外部浏览器"
            }
        }

        @JavascriptInterface
        fun clearWebViewCookies() {
            runOnUiThread {
                val cm = CookieManager.getInstance()
                cm.removeAllCookies {
                    cm.flush()
                }
            }
        }

        @JavascriptInterface
        fun openAuthWebView() {
            runOnUiThread {
                val intent = Intent(this@MainActivity, AuthWebViewActivity::class.java)
                authLauncher.launch(intent)
            }
        }

        @JavascriptInterface
        fun refreshWidget() {
            TimetableWidgetProvider.triggerRefresh(applicationContext)
        }
    }

    companion object {
        init {
            System.loadLibrary("ylxy_app_lib")
        }
    }
}
