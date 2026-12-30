package com.ylxy.rust

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.view.View
import android.widget.RemoteViews
import org.json.JSONObject
import java.io.File
import java.util.Calendar
import java.util.TimeZone

/**
 * Lightweight Home Screen Timetable Widget.
 * - Reads `widget_timetable.json` written atomically by Rust (zero Tauri/WebView startup).
 * - Uses UTC-noon calendar epoch days so week calculation is immune to DST/timezone shifts.
 * - Keeps previous valid widget content on transient parse failure.
 */
class TimetableWidgetProvider : AppWidgetProvider() {

    override fun onUpdate(context: Context, appWidgetManager: AppWidgetManager, appWidgetIds: IntArray) {
        for (appWidgetId in appWidgetIds) {
            updateWidget(context, appWidgetManager, appWidgetId)
        }
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        if (intent.action == ACTION_REFRESH) {
            val mgr = AppWidgetManager.getInstance(context)
            val ids = mgr.getAppWidgetIds(ComponentName(context, TimetableWidgetProvider::class.java))
            onUpdate(context, mgr, ids)
        }
    }

    private fun updateWidget(context: Context, mgr: AppWidgetManager, widgetId: Int) {
        val views = RemoteViews(context.packageName, R.layout.widget_timetable)

        val openIntent = Intent(context, MainActivity::class.java)
        val openPi = PendingIntent.getActivity(
            context, 0, openIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        views.setOnClickPendingIntent(R.id.widget_root, openPi)

        val refreshIntent = Intent(context, TimetableWidgetProvider::class.java).apply { action = ACTION_REFRESH }
        val refreshPi = PendingIntent.getBroadcast(
            context, 1, refreshIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        views.setOnClickPendingIntent(R.id.widget_refresh, refreshPi)

        val snapshotFile = File(context.filesDir, "widget_timetable.json")
        if (!snapshotFile.exists()) {
            views.setTextViewText(R.id.widget_header, "今日课表 · 未同步")
            views.setTextViewText(R.id.widget_empty, "点击打开「智慧榆苑轻享」同步课表")
            views.setViewVisibility(R.id.widget_empty, View.VISIBLE)
            hideSlots(views)
            mgr.updateAppWidget(widgetId, views)
            return
        }

        val json = try {
            JSONObject(snapshotFile.readText(Charsets.UTF_8))
        } catch (_: Exception) {
            // Preserve previous rendered widget state on transient read/parse failure
            return
        }

        val startDateStr = json.optString("startDate", "")
        val totalWeeks = json.optInt("totalWeeks", 18)
        val currentWeek = computeWeekUtcNoon(startDateStr, totalWeeks)
        val cal = Calendar.getInstance()
        val dow = when (cal.get(Calendar.DAY_OF_WEEK)) {
            Calendar.MONDAY -> 1
            Calendar.TUESDAY -> 2
            Calendar.WEDNESDAY -> 3
            Calendar.THURSDAY -> 4
            Calendar.FRIDAY -> 5
            Calendar.SATURDAY -> 6
            else -> 7
        }
        val dayLabel = listOf("", "周一", "周二", "周三", "周四", "周五", "周六", "周日")[dow]
        views.setTextViewText(R.id.widget_header, "$dayLabel · 第${currentWeek}周")

        val sectionMap = mutableMapOf<Int, String>()
        val secArr = json.optJSONArray("sectionTimes")
        if (secArr != null) {
            for (i in 0 until secArr.length()) {
                val s = secArr.getJSONObject(i)
                sectionMap[s.optInt("section")] = s.optString("start")
            }
        }

        data class Row(val sec: Int, val title: String, val meta: String)
        val todayRows = mutableListOf<Row>()
        val courses = json.optJSONArray("courses")
        if (courses != null) {
            for (i in 0 until courses.length()) {
                val c = courses.getJSONObject(i)
                if (c.optInt("dayOfWeek") != dow) continue
                val mask = c.optLong("weeksBitmap", 0L)
                if ((mask and (1L shl (currentWeek - 1))) == 0L) continue
                val startSec = c.optInt("startSection", 1)
                val span = c.optInt("sectionSpan", 2)
                val timeStr = sectionMap[startSec] ?: "第${startSec}节"
                val name = c.optString("name", "课程")
                val loc = c.optString("location", "")
                todayRows.add(Row(startSec, "$timeStr  $name", "第${startSec}-${startSec + span - 1}节 · $loc"))
            }
        }
        todayRows.sortBy { it.sec }

        hideSlots(views)
        if (todayRows.isEmpty()) {
            views.setTextViewText(R.id.widget_empty, "今天没有课，好好休息 ☕")
            views.setViewVisibility(R.id.widget_empty, View.VISIBLE)
        } else {
            views.setViewVisibility(R.id.widget_empty, View.GONE)
            val slotIds = listOf(
                R.id.widget_slot_1 to R.id.widget_slot_1_meta,
                R.id.widget_slot_2 to R.id.widget_slot_2_meta,
                R.id.widget_slot_3 to R.id.widget_slot_3_meta,
                R.id.widget_slot_4 to R.id.widget_slot_4_meta
            )
            todayRows.take(4).forEachIndexed { idx, row ->
                val (tId, mId) = slotIds[idx]
                views.setTextViewText(tId, row.title)
                views.setTextViewText(mId, row.meta)
                views.setViewVisibility(tId, View.VISIBLE)
                views.setViewVisibility(mId, View.VISIBLE)
            }
        }

        mgr.updateAppWidget(widgetId, views)
    }

    private fun hideSlots(views: RemoteViews) {
        for (id in listOf(
            R.id.widget_slot_1, R.id.widget_slot_1_meta,
            R.id.widget_slot_2, R.id.widget_slot_2_meta,
            R.id.widget_slot_3, R.id.widget_slot_3_meta,
            R.id.widget_slot_4, R.id.widget_slot_4_meta
        )) {
            views.setViewVisibility(id, View.GONE)
        }
    }

    private fun computeWeekUtcNoon(startDateStr: String, totalWeeks: Int): Int {
        return try {
            val parts = startDateStr.split("-")
            if (parts.size != 3) return 1
            val startDay = epochDayUtcNoon(parts[0].toInt(), parts[1].toInt() - 1, parts[2].toInt())
            val localToday = Calendar.getInstance()
            val todayDay = epochDayUtcNoon(
                localToday.get(Calendar.YEAR),
                localToday.get(Calendar.MONTH),
                localToday.get(Calendar.DAY_OF_MONTH)
            )
            val diffDays = todayDay - startDay
            if (diffDays < 0) 1 else (diffDays / 7 + 1).coerceIn(1, totalWeeks.coerceAtLeast(1))
        } catch (_: Exception) {
            1
        }
    }

    private fun epochDayUtcNoon(year: Int, monthZeroBased: Int, day: Int): Int {
        val cal = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply {
            clear()
            set(year, monthZeroBased, day, 12, 0, 0)
        }
        return (cal.timeInMillis / 86_400_000L).toInt()
    }

    companion object {
        const val ACTION_REFRESH = "com.ylxy.rust.WIDGET_REFRESH"

        fun triggerRefresh(context: Context) {
            val intent = Intent(context, TimetableWidgetProvider::class.java).apply {
                action = ACTION_REFRESH
            }
            context.sendBroadcast(intent)
        }
    }
}
