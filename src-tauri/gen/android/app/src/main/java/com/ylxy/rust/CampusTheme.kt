package com.ylxy.rust

import android.app.Activity
import android.content.Context
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.WindowInsetsControllerCompat

/** Semantic colours from the accepted art delivery v1.0. No service/auth behaviour. */
object CampusTheme {
    data class Colors(val surface:Int,val text:Int,val muted:Int,val primary:Int,val onPrimary:Int,val soft:Int,val warning:Int,val border:Int)
    fun isDark(context:Context):Boolean {
        val app=WidgetPrefs.load(context).appTheme
        return if(app=="system") (context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK)==Configuration.UI_MODE_NIGHT_YES else app=="night"
    }
    fun colors(context:Context):Colors = if(isDark(context)) Colors(
        Color.parseColor("#142536"),Color.parseColor("#EDF4FC"),Color.parseColor("#ADC1D5"),Color.parseColor("#8ABEFF"),Color.parseColor("#092441"),Color.parseColor("#1B3655"),Color.parseColor("#F3CB78"),Color.parseColor("#395066")
    ) else Colors(Color.WHITE,Color.parseColor("#142C40"),Color.parseColor("#496176"),Color.parseColor("#155FC1"),Color.WHITE,Color.parseColor("#E5EFFD"),Color.parseColor("#845400"),Color.parseColor("#CAD6E2"))
    @Suppress("DEPRECATION")
    fun applyWindow(activity:Activity){
        val c=colors(activity);activity.window.statusBarColor=c.surface;activity.window.navigationBarColor=c.surface
        WindowInsetsControllerCompat(activity.window,activity.window.decorView).apply{isAppearanceLightStatusBars=!isDark(activity);isAppearanceLightNavigationBars=!isDark(activity)}
    }
    fun toolbar(activity:Activity,bar:LinearLayout){
        applyWindow(activity);bar.setBackgroundColor(colors(activity).surface)
        for(i in 0 until bar.childCount){val child=bar.getChildAt(i);if(child.isClickable){child.minimumWidth=(48*activity.resources.displayMetrics.density).toInt();child.minimumHeight=child.minimumWidth;if(child is TextView){child.gravity=Gravity.CENTER;child.contentDescription=child.text;child.isFocusable=true}}}
    }
    fun action(view:TextView,primary:Boolean){val c=colors(view.context);view.background=GradientDrawable().apply{setColor(if(primary)c.primary else c.soft);cornerRadius=12*view.resources.displayMetrics.density};view.setTextColor(if(primary)c.onPrimary else c.primary);view.minHeight=(48*view.resources.displayMetrics.density).toInt()}
}
