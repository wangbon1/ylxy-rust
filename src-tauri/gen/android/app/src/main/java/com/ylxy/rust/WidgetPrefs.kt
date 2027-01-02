package com.ylxy.rust

import android.content.Context
import org.json.JSONObject

/**
 * Persisted customization preferences for the Android Home Screen widget.
 * Stored in app-private SharedPreferences using synchronous `.commit()` so
 * immediate AppWidget broadcasts always read the latest settings.
 */
object WidgetPrefs {
    private const val PREFS_NAME = "ylxy_widget_prefs"
    private const val KEY_WIDGET_THEME = "widget_theme"
    private const val KEY_APP_THEME = "app_theme"
    private const val KEY_OPACITY = "widget_opacity"

    const val THEME_FOLLOW_APP = "follow_app"
    const val DEFAULT_APP_THEME = "system"
    const val DEFAULT_WIDGET_THEME = THEME_FOLLOW_APP
    const val DEFAULT_OPACITY = 100
    const val MIN_OPACITY = 25
    const val MAX_OPACITY = 100

    private val APP_THEMES = setOf("system", "mint", "sakura", "lavender", "night")
    private val WIDGET_THEMES = setOf(THEME_FOLLOW_APP, "mint", "sakura", "lavender", "night")

    data class Data(
        val theme: String,
        val appTheme: String,
        val opacity: Int
    )

    fun load(context: Context): Data {
        val sp = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val rawTheme = sp.getString(KEY_WIDGET_THEME, DEFAULT_WIDGET_THEME) ?: DEFAULT_WIDGET_THEME
        val rawAppTheme = sp.getString(KEY_APP_THEME, DEFAULT_APP_THEME) ?: DEFAULT_APP_THEME
        val rawOpacity = sp.getInt(KEY_OPACITY, DEFAULT_OPACITY)
        return Data(
            theme = sanitizeWidgetTheme(rawTheme),
            appTheme = sanitizeAppTheme(rawAppTheme),
            opacity = rawOpacity.coerceIn(MIN_OPACITY, MAX_OPACITY)
        )
    }

    fun saveWidgetPrefs(context: Context, themeId: String, opacity: Int): Boolean {
        val safeTheme = sanitizeWidgetTheme(themeId)
        val safeOpacity = opacity.coerceIn(MIN_OPACITY, MAX_OPACITY)
        val sp = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        return sp.edit()
            .putString(KEY_WIDGET_THEME, safeTheme)
            .putInt(KEY_OPACITY, safeOpacity)
            .commit()
    }

    fun saveAppTheme(context: Context, themeId: String): Boolean {
        val safeTheme = sanitizeAppTheme(themeId)
        val sp = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        return sp.edit()
            .putString(KEY_APP_THEME, safeTheme)
            .commit()
    }

    fun resolveEffectiveTheme(context: Context): String {
        val data = load(context)
        val raw=if (data.theme == THEME_FOLLOW_APP) data.appTheme else data.theme
        return if(raw=="system") { if((context.resources.configuration.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK)==android.content.res.Configuration.UI_MODE_NIGHT_YES) "night" else "mint" } else raw
    }

    fun toJson(context: Context): String {
        val data = load(context)
        return JSONObject().apply {
            put("theme", data.theme)
            put("opacity", data.opacity)
        }.toString()
    }

    private fun sanitizeWidgetTheme(raw: String): String {
        val normalized = raw.trim()
        return if (normalized in WIDGET_THEMES) normalized else DEFAULT_WIDGET_THEME
    }

    private fun sanitizeAppTheme(raw: String): String {
        val normalized = raw.trim()
        return if (normalized in APP_THEMES) normalized else DEFAULT_APP_THEME
    }
}
