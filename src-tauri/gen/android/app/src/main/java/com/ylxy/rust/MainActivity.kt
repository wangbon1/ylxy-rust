package com.ylxy.rust

import android.app.Activity
import android.app.AppOpsManager
import android.appwidget.AppWidgetManager
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Process
import android.provider.Settings
import android.util.Log
import android.widget.RemoteViews
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.view.ViewCompat
import androidx.core.content.FileProvider
import androidx.core.view.WindowInsetsCompat
import org.json.JSONObject
import java.io.File
import kotlin.math.ceil

class MainActivity : TauriActivity() {

    private var mainWebView: WebView? = null
    @Volatile private var safeTopDp: Int = 0
    @Volatile private var safeBottomDp: Int = 0
    @Volatile private var pendingOpenTab: String = ""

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
        CampusTheme.applyWindow(this)
        captureOpenTabIntent(intent)
        val backCallback = object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                val webView = mainWebView
                fun delegateBack() {
                    isEnabled = false
                    onBackPressedDispatcher.onBackPressed()
                    isEnabled = true
                }
                if (webView == null) { delegateBack(); return }
                webView.evaluateJavascript("Boolean(window.__ylxyHandleBack && window.__ylxyHandleBack())") { handled ->
                    if (handled != "true") delegateBack()
                }
            }
        }
        onBackPressedDispatcher.addCallback(this, backCallback)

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

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        captureOpenTabIntent(intent)
        dispatchPendingOpenTab()
    }

    private fun captureOpenTabIntent(intent: Intent?) {
        val raw = intent?.getStringExtra(EXTRA_OPEN_TAB)?.trim() ?: return
        if (raw in ALLOWED_OPEN_TABS) {
            pendingOpenTab = raw
        }
    }

    private fun dispatchPendingOpenTab() {
        val tab = pendingOpenTab
        if (tab.isEmpty()) return
        val wv = mainWebView ?: return
        val tabLit = JSONObject.quote(tab)
        wv.post {
            wv.evaluateJavascript(
                "window.__onYlxyOpenTab && window.__onYlxyOpenTab($tabLit);",
                null
            )
        }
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
        fun shareIcsFile(filename: String, content: String): String {
            if (!Regex("^[a-zA-Z0-9._-]{1,64}\\.ics$").matches(filename) || filename.contains("..")) {
                return "error:文件名无效"
            }
            if (!content.startsWith("BEGIN:VCALENDAR") || content.toByteArray(Charsets.UTF_8).size > 2 * 1024 * 1024) {
                return "error:日历内容无效或超过大小限制"
            }
            if (isFinishing || isDestroyed) return "error:当前页面已关闭"
            return try {
                val dir = File(cacheDir, "ics")
                if (!dir.exists() && !dir.mkdirs()) return "error:无法创建日历目录"
                val file = File(dir, filename)
                file.writeText(content, Charsets.UTF_8)
                val uri = FileProvider.getUriForFile(applicationContext, "$packageName.fileprovider", file)
                val latch = java.util.concurrent.CountDownLatch(1)
                val result = java.util.concurrent.atomic.AtomicReference("error:日历启动超时")
                runOnUiThread {
                    try {
                        try {
                            startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, "text/calendar")
                                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
                        } catch (_: ActivityNotFoundException) {
                            val send = Intent(Intent.ACTION_SEND).apply {
                                type = "text/calendar"
                                putExtra(Intent.EXTRA_STREAM, uri)
                                clipData = ClipData.newUri(contentResolver, "日历", uri)
                                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                            }
                            startActivity(Intent.createChooser(send, "分享日历"))
                        }
                        result.set("ok")
                    } catch (err: Exception) {
                        Log.w("YlxyCalendar", "分享失败: " + err.javaClass.simpleName)
                        result.set("error:无法打开日历")
                    } finally {
                        latch.countDown()
                    }
                }
                latch.await(2, java.util.concurrent.TimeUnit.SECONDS)
                result.get()
            } catch (_: Exception) {
                "error:无法准备日历分享"
            }
        }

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

        private fun isMiuiShortcutBlocked(): Boolean {
            return try {
                val ops = getSystemService(Context.APP_OPS_SERVICE) as? AppOpsManager ?: return false
                val method = AppOpsManager::class.java.getMethod(
                    "checkOpNoThrow",
                    Int::class.javaPrimitiveType,
                    Int::class.javaPrimitiveType,
                    String::class.java
                )
                val mode = method.invoke(ops, 10017, Process.myUid(), packageName) as? Int
                mode == AppOpsManager.MODE_IGNORED
            } catch (_: Exception) {
                false
            }
        }

        @JavascriptInterface
        fun requestPinWidget(): String {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
                return "unsupported:当前系统版本不支持应用内添加，请在桌面长按空白处手动添加"
            }
            if (isMiuiShortcutBlocked()) {
                return "permission:小米/澎湃OS 未开启「桌面快捷方式」权限，系统拦截了添加弹窗。请点击下方「去开启权限」允许后再试"
            }
            return try {
                val mgr = AppWidgetManager.getInstance(applicationContext)
                val provider = ComponentName(applicationContext, TimetableWidgetProvider::class.java)
                val supported = mgr.isRequestPinAppWidgetSupported
                Log.d("YlxyWidget", "pin supported=$supported")
                if (!supported) {
                    "unsupported:当前桌面启动器不支持一键添加，请在桌面双指捏合 → 添加小部件 → 底部「Android 小部件」中查找「智慧榆苑轻享」"
                } else {
                    var accepted = false
                    val latch = java.util.concurrent.CountDownLatch(1)
                    runOnUiThread {
                        accepted = try {
                            val extras = Bundle().apply {
                                putParcelable(
                                    AppWidgetManager.EXTRA_APPWIDGET_PREVIEW,
                                    RemoteViews(packageName, R.layout.widget_timetable_preview)
                                )
                            }
                            mgr.requestPinAppWidget(provider, extras, null).also {
                                Log.d("YlxyWidget", "pin result=$it")
                            }
                        } catch (err: Exception) {
                            Log.w("YlxyWidget", "pin failed: ${err.javaClass.simpleName}")
                            false
                        } finally {
                            latch.countDown()
                        }
                    }
                    latch.await(2, java.util.concurrent.TimeUnit.SECONDS)
                    if (accepted) {
                        "ok"
                    } else {
                        "unsupported:系统未允许添加请求，请在手机权限管理中开启「桌面快捷方式」权限，或在桌面「Android 小部件」中手动添加"
                    }
                }
            } catch (_: Exception) {
                "error:无法唤起系统添加小组件弹窗，请在桌面「Android 小部件」中手动添加"
            }
        }

        @JavascriptInterface
        fun openAppPermissionSettings(): String {
            return try {
                runOnUiThread {
                    val miuiIntent = Intent("miui.intent.action.APP_PERM_EDITOR").apply {
                        putExtra("extra_pkgname", packageName)
                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    try {
                        startActivity(miuiIntent)
                    } catch (_: Exception) {
                        val fallback = Intent(
                            Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                            Uri.fromParts("package", packageName, null)
                        ).apply {
                            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                        }
                        try {
                            startActivity(fallback)
                        } catch (_: Exception) {
                        }
                    }
                }
                "ok"
            } catch (_: Exception) {
                "error:无法打开系统应用权限设置"
            }
        }

        @JavascriptInterface
        fun setAppTheme(themeId: String) {
            WidgetPrefs.saveAppTheme(applicationContext, themeId)
            runOnUiThread { CampusTheme.applyWindow(this@MainActivity) }
            val current = WidgetPrefs.load(applicationContext)
            if (current.theme == WidgetPrefs.THEME_FOLLOW_APP) {
                TimetableWidgetProvider.triggerRefresh(applicationContext)
            }
        }

        @JavascriptInterface
        fun getWidgetPrefsJson(): String = WidgetPrefs.toJson(applicationContext)

        @JavascriptInterface
        fun setWidgetPrefs(themeId: String, opacity: Int): String {
            WidgetPrefs.saveWidgetPrefs(applicationContext, themeId, opacity)
            TimetableWidgetProvider.triggerRefresh(applicationContext)
            return "ok"
        }

        @JavascriptInterface
        fun consumePendingTab(): String {
            val tab = pendingOpenTab
            pendingOpenTab = ""
            return if (tab in ALLOWED_OPEN_TABS) tab else ""
        }
    }

    companion object {
        const val EXTRA_OPEN_TAB = "ylxy_open_tab"
        private val ALLOWED_OPEN_TABS = setOf("timetable", "academic", "todos")

        init {
            System.loadLibrary("ylxy_app_lib")
        }
    }
}
