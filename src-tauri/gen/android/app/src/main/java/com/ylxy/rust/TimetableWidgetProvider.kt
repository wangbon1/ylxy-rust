package com.ylxy.rust

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.view.View
import android.widget.RemoteViews
import org.json.JSONObject
import java.io.File
import java.util.Calendar
import java.util.TimeZone

/**
 * Lightweight Home Screen "Today Schedule" Aggregated Widget.
 * - Reads `widget_timetable.json` written atomically by Rust (zero Tauri/WebView startup).
 * - Displays today's courses (with live in-progress highlight & finished dimming),
 *   upcoming exams (0..30 days countdown), and pending todos.
 * - Supports independent theme & background opacity via [WidgetPrefs].
 * - Uses UTC-noon calendar epoch days so week/countdown math is immune to DST shifts.
 */
class TimetableWidgetProvider : AppWidgetProvider() {

    private data class WidgetPalette(
        val bgDrawableRes: Int,
        val primaryText: Int,
        val mutedText: Int,
        val finishedText: Int,
        val accentText: Int,
        val accentBar: Int,
        val badgeText: Int,
        val divider: Int
    )

    private data class CourseRow(
        val startSection: Int,
        val sectionSpan: Int,
        val startMin: Int?,
        val endMin: Int?,
        val status: Int, // 0 = ongoing, 1 = upcoming/unknown, 2 = finished
        val title: String,
        val meta: String
    )

    private data class ExamRow(
        val diffDays: Int,
        val examDate: String,
        val startTime: String,
        val title: String,
        val badge: String
    )

    private fun paletteFor(themeId: String): WidgetPalette {
        return when (themeId) {
            "sakura" -> WidgetPalette(
                bgDrawableRes = R.drawable.widget_bg_sakura,
                primaryText = Color.parseColor("#2A1620"),
                mutedText = Color.parseColor("#6D4A58"),
                finishedText = Color.parseColor("#9A7B88"),
                accentText = Color.parseColor("#963859"),
                accentBar = Color.parseColor("#D85B87"),
                badgeText = Color.parseColor("#A61458"),
                divider = Color.parseColor("#47D85B87")
            )
            "lavender" -> WidgetPalette(
                bgDrawableRes = R.drawable.widget_bg_lavender,
                primaryText = Color.parseColor("#1E1A33"),
                mutedText = Color.parseColor("#5A5378"),
                finishedText = Color.parseColor("#8A84A3"),
                accentText = Color.parseColor("#594292"),
                accentBar = Color.parseColor("#7864C5"),
                badgeText = Color.parseColor("#7E22CE"),
                divider = Color.parseColor("#477864C5")
            )
            "night" -> WidgetPalette(
                bgDrawableRes = R.drawable.widget_bg_night,
                primaryText = Color.parseColor("#EAFBF9"),
                mutedText = Color.parseColor("#9CC7CC"),
                finishedText = Color.parseColor("#607E86"),
                accentText = Color.parseColor("#7AF2E8"),
                accentBar = Color.parseColor("#7AF2E8"),
                badgeText = Color.parseColor("#FF99C8"),
                divider = Color.parseColor("#3D7AF2E8")
            )
            else -> WidgetPalette(
                bgDrawableRes = R.drawable.widget_bg_mint,
                primaryText = Color.parseColor("#11252C"),
                mutedText = Color.parseColor("#3B5B64"),
                finishedText = Color.parseColor("#769198"),
                accentText = Color.parseColor("#0A6363"),
                accentBar = Color.parseColor("#39C5BB"),
                badgeText = Color.parseColor("#A61458"),
                divider = Color.parseColor("#4D39C5BB")
            )
        }
    }

    override fun onUpdate(context: Context, appWidgetManager: AppWidgetManager, appWidgetIds: IntArray) {
        for (appWidgetId in appWidgetIds) {
            updateWidget(context, appWidgetManager, appWidgetId)
        }
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        val action = intent.action ?: return
        if (
            action == Intent.ACTION_DATE_CHANGED ||
            action == Intent.ACTION_TIMEZONE_CHANGED ||
            action == Intent.ACTION_TIME_CHANGED
        ) {
            val mgr = AppWidgetManager.getInstance(context)
            val ids = mgr.getAppWidgetIds(ComponentName(context, TimetableWidgetProvider::class.java))
            if (ids.isNotEmpty()) {
                onUpdate(context, mgr, ids)
            }
        }
    }

    private fun updateWidget(context: Context, mgr: AppWidgetManager, widgetId: Int) {
        val views = RemoteViews(context.packageName, R.layout.widget_timetable)
        val prefs = WidgetPrefs.load(context)
        val effectiveTheme = if (prefs.theme == WidgetPrefs.THEME_FOLLOW_APP) prefs.appTheme else prefs.theme
        val palette = paletteFor(effectiveTheme)
        val bgAlpha = ((prefs.opacity.coerceIn(WidgetPrefs.MIN_OPACITY, WidgetPrefs.MAX_OPACITY) * 255) / 100)
            .coerceIn(0, 255)

        // Apply theme palette & opacity (image alpha only, keeping text crisp & readable).
        views.setImageViewResource(R.id.widget_bg_image, palette.bgDrawableRes)
        views.setInt(R.id.widget_bg_image, "setImageAlpha", bgAlpha)
        views.setInt(R.id.widget_accent_bar, "setBackgroundColor", palette.accentBar)
        views.setInt(R.id.widget_divider, "setBackgroundColor", palette.divider)
        views.setInt(R.id.widget_exams_divider, "setBackgroundColor", palette.divider)
        views.setInt(R.id.widget_todos_divider, "setBackgroundColor", palette.divider)
        views.setTextColor(R.id.widget_header, palette.accentText)
        views.setTextColor(R.id.widget_summary, palette.badgeText)
        views.setTextColor(R.id.widget_refresh, palette.accentText)
        views.setTextColor(R.id.widget_empty, palette.mutedText)
        views.setTextColor(R.id.widget_courses_label, palette.accentText)
        views.setTextColor(R.id.widget_courses_empty, palette.mutedText)
        views.setTextColor(R.id.widget_course_more, palette.mutedText)
        views.setTextColor(R.id.widget_exams_label, palette.badgeText)
        views.setTextColor(R.id.widget_todos_label, palette.accentText)
        views.setTextColor(R.id.widget_todo_more, palette.mutedText)

        // Distinct PendingIntents (unique requestCodes 0..4) for deep-linking & refresh.
        views.setOnClickPendingIntent(R.id.widget_root, buildOpenTabPendingIntent(context, 0, "timetable"))
        views.setOnClickPendingIntent(R.id.widget_courses_box, buildOpenTabPendingIntent(context, 1, "timetable"))
        views.setOnClickPendingIntent(R.id.widget_exams_box, buildOpenTabPendingIntent(context, 2, "academic"))
        views.setOnClickPendingIntent(R.id.widget_todos_box, buildOpenTabPendingIntent(context, 3, "todos"))

        val refreshIntent = Intent(context, WidgetRefreshReceiver::class.java)
        val refreshPi = PendingIntent.getBroadcast(
            context, 4, refreshIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        views.setOnClickPendingIntent(R.id.widget_refresh, refreshPi)

        val snapshotFile = resolveSnapshotFile(context)
        if (snapshotFile == null) {
            views.setTextViewText(R.id.widget_header, "今日日程 · 未同步")
            views.setTextViewText(R.id.widget_summary, "")
            views.setTextViewText(R.id.widget_empty, "点击打开「智慧榆苑轻享」同步日程")
            views.setViewVisibility(R.id.widget_empty, View.VISIBLE)
            hideAllSections(views)
            mgr.updateAppWidget(widgetId, views)
            return
        }

        val json = try {
            JSONObject(snapshotFile.readText(Charsets.UTF_8))
        } catch (_: Exception) {
            // Preserve previous rendered widget state on transient read/parse failure
            return
        }

        val localNow = Calendar.getInstance()
        val todayEpochDay = epochDayUtcNoon(
            localNow.get(Calendar.YEAR),
            localNow.get(Calendar.MONTH),
            localNow.get(Calendar.DAY_OF_MONTH)
        )
        val nowMinutes = localNow.get(Calendar.HOUR_OF_DAY) * 60 + localNow.get(Calendar.MINUTE)
        val dow = when (localNow.get(Calendar.DAY_OF_WEEK)) {
            Calendar.MONDAY -> 1
            Calendar.TUESDAY -> 2
            Calendar.WEDNESDAY -> 3
            Calendar.THURSDAY -> 4
            Calendar.FRIDAY -> 5
            Calendar.SATURDAY -> 6
            else -> 7
        }
        val dayLabel = listOf("", "周一", "周二", "周三", "周四", "周五", "周六", "周日")[dow]
        val dateShort = "${localNow.get(Calendar.MONTH) + 1}/${localNow.get(Calendar.DAY_OF_MONTH)}"

        val startDateStr = json.optString("startDate", "")
        val totalWeeks = json.optInt("totalWeeks", 18).coerceAtLeast(1)
        val (hasValidStart, rawWeek, inTerm) = computeTermWeek(startDateStr, totalWeeks, todayEpochDay)

        val headerText = when {
            inTerm -> "$dayLabel · 第${rawWeek}周 · $dateShort"
            hasValidStart && rawWeek < 1 -> "$dayLabel · 未开学 · $dateShort"
            hasValidStart && rawWeek > totalWeeks -> "$dayLabel · 非教学周 · $dateShort"
            else -> "$dayLabel · 今日日程 · $dateShort"
        }
        views.setTextViewText(R.id.widget_header, headerText)

        // Parse section bell times
        val secStartMap = mutableMapOf<Int, String>()
        val secEndMap = mutableMapOf<Int, String>()
        val secArr = json.optJSONArray("sectionTimes")
        if (secArr != null) {
            for (i in 0 until secArr.length()) {
                val s = secArr.optJSONObject(i) ?: continue
                val sec = s.optInt("section")
                val st = s.optString("start", "")
                val en = s.optString("end", "")
                if (sec > 0) {
                    if (st.isNotBlank()) secStartMap[sec] = st
                    if (en.isNotBlank()) secEndMap[sec] = en
                }
            }
        }

        // Parse today's courses
        val todayCourses = mutableListOf<CourseRow>()
        val coursesArr = json.optJSONArray("courses")
        if (inTerm && coursesArr != null) {
            val weekBit = 1L shl (rawWeek - 1)
            for (i in 0 until coursesArr.length()) {
                val c = coursesArr.optJSONObject(i) ?: continue
                if (c.optInt("dayOfWeek") != dow) continue
                val mask = c.optLong("weeksBitmap", 0L)
                if ((mask and weekBit) == 0L) continue
                val startSec = c.optInt("startSection", 1).coerceAtLeast(1)
                val span = c.optInt("sectionSpan", 2).coerceAtLeast(1)
                val endSec = startSec + span - 1
                val startTime = secStartMap[startSec] ?: ""
                val endTime = secEndMap[endSec] ?: secEndMap[startSec] ?: ""
                val startMin = parseMinutes(startTime)
                val endMin = parseMinutes(endTime)
                val status = when {
                    startMin != null && endMin != null && nowMinutes in startMin..endMin -> 0
                    endMin != null && nowMinutes > endMin -> 2
                    else -> 1
                }
                val name = c.optString("name", "课程")
                val loc = c.optString("location", "")
                val timeLabel = if (startTime.isNotBlank()) startTime else "第${startSec}节"
                val prefix = if (status == 0) "● " else ""
                val metaParts = mutableListOf("第${startSec}-${endSec}节")
                if (loc.isNotBlank()) metaParts.add(loc)
                if (status == 0) metaParts.add("进行中")
                else if (status == 2) metaParts.add("已结束")
                todayCourses.add(
                    CourseRow(
                        startSection = startSec,
                        sectionSpan = span,
                        startMin = startMin,
                        endMin = endMin,
                        status = status,
                        title = "$prefix$timeLabel  $name",
                        meta = metaParts.joinToString(" · ")
                    )
                )
            }
        }
        todayCourses.sortBy { it.startSection }

        // Parse upcoming exams (0..30 days)
        val upcomingExams = mutableListOf<ExamRow>()
        val examsArr = json.optJSONArray("exams")
        if (examsArr != null) {
            for (i in 0 until examsArr.length()) {
                val e = examsArr.optJSONObject(i) ?: continue
                val examDate = e.optString("examDate", "").trim()
                val examEpoch = parseIsoEpochDay(examDate) ?: continue
                val diff = examEpoch - todayEpochDay
                if (diff !in 0..30) continue
                val courseName = e.optString("courseName", "考试").trim().ifEmpty { "考试" }
                val startTime = e.optString("startTime", "").trim()
                val location = e.optString("location", "").trim()
                val mmDd = if (examDate.length >= 10) examDate.substring(5, 10) else examDate
                val badge = if (diff == 0) {
                    if (startTime.isNotBlank()) "今天 $startTime" else "今天"
                } else {
                    "${diff}天后 · $mmDd"
                }
                val title = if (location.isNotBlank()) "$courseName · $location" else courseName
                upcomingExams.add(ExamRow(diff, examDate, startTime, title, badge))
            }
        }
        upcomingExams.sortWith(compareBy({ it.diffDays }, { it.startTime }, { it.title }))

        // Parse pending todos
        data class TodoRow(val title: String, val dueAt: String)
        val pendingTodos = mutableListOf<TodoRow>()
        val todosArr = json.optJSONArray("todos")
        if (todosArr != null) {
            for (i in 0 until todosArr.length()) {
                val t = todosArr.optJSONObject(i) ?: continue
                val title = t.optString("title", "").trim()
                if (title.isEmpty()) continue
                val dueAt = if (t.isNull("dueAt")) "" else t.optString("dueAt", "").trim()
                pendingTodos.add(TodoRow(title, dueAt))
            }
        }

        // Compact header counters
        views.setTextViewText(
            R.id.widget_summary,
            "课${todayCourses.size} 考${upcomingExams.size} 待${pendingTodos.size}"
        )

        hideAllSections(views)
        val allEmpty = todayCourses.isEmpty() && upcomingExams.isEmpty() && pendingTodos.isEmpty()
        if (allEmpty) {
            val emptyMsg = when {
                hasValidStart && !inTerm && rawWeek < 1 -> "学期尚未开始，暂无今日日程 ☕"
                hasValidStart && !inTerm && rawWeek > totalWeeks -> "当前非教学周，暂无待办与近期考试 ☕"
                else -> "今天没有课程、考试或待办，好好休息 ☕"
            }
            views.setTextViewText(R.id.widget_empty, emptyMsg)
            views.setViewVisibility(R.id.widget_empty, View.VISIBLE)
            mgr.updateAppWidget(widgetId, views)
            return
        }

        views.setViewVisibility(R.id.widget_empty, View.GONE)

        // Section 1: Courses (smart prioritization when overflowing slot budget)
        val hasLowerSections = upcomingExams.isNotEmpty() || pendingTodos.isNotEmpty()
        val courseBudget = if (hasLowerSections) 3 else 4
        if (todayCourses.isNotEmpty() || !hasLowerSections) {
            views.setViewVisibility(R.id.widget_courses_box, View.VISIBLE)
            if (todayCourses.isEmpty()) {
                val msg = if (!inTerm && hasValidStart) "当前非教学周" else "今天没有课，好好休息 ☕"
                views.setTextViewText(R.id.widget_courses_empty, msg)
                views.setViewVisibility(R.id.widget_courses_empty, View.VISIBLE)
            } else {
                views.setViewVisibility(R.id.widget_courses_empty, View.GONE)
                val visibleCourses = selectPriorityCourses(todayCourses, courseBudget)
                val slotIds = listOf(
                    R.id.widget_slot_1 to R.id.widget_slot_1_meta,
                    R.id.widget_slot_2 to R.id.widget_slot_2_meta,
                    R.id.widget_slot_3 to R.id.widget_slot_3_meta,
                    R.id.widget_slot_4 to R.id.widget_slot_4_meta
                )
                visibleCourses.forEachIndexed { idx, row ->
                    val (tId, mId) = slotIds[idx]
                    val titleColor = when (row.status) {
                        0 -> palette.accentText
                        2 -> palette.finishedText
                        else -> palette.primaryText
                    }
                    val metaColor = if (row.status == 2) palette.finishedText else palette.mutedText
                    views.setTextViewText(tId, row.title)
                    views.setTextColor(tId, titleColor)
                    views.setTextViewText(mId, row.meta)
                    views.setTextColor(mId, metaColor)
                    views.setViewVisibility(tId, View.VISIBLE)
                    views.setViewVisibility(mId, View.VISIBLE)
                }
                val hiddenCount = todayCourses.size - visibleCourses.size
                if (hiddenCount > 0) {
                    views.setTextViewText(R.id.widget_course_more, "今日还有 ${hiddenCount} 节课未展开，点击查看全部")
                    views.setViewVisibility(R.id.widget_course_more, View.VISIBLE)
                }
            }
        }

        // Section 2: Upcoming Exams (up to 2)
        if (upcomingExams.isNotEmpty()) {
            views.setViewVisibility(R.id.widget_exams_box, View.VISIBLE)
            val showTopDivider = todayCourses.isNotEmpty()
            views.setViewVisibility(R.id.widget_exams_divider, if (showTopDivider) View.VISIBLE else View.GONE)
            val examSlots = listOf(
                Triple(R.id.widget_exam_1, R.id.widget_exam_1_title, R.id.widget_exam_1_badge),
                Triple(R.id.widget_exam_2, R.id.widget_exam_2_title, R.id.widget_exam_2_badge)
            )
            upcomingExams.take(2).forEachIndexed { idx, exam ->
                val (rowId, titleId, badgeId) = examSlots[idx]
                views.setTextViewText(titleId, exam.title)
                views.setTextColor(titleId, palette.primaryText)
                views.setTextViewText(badgeId, exam.badge)
                views.setTextColor(badgeId, palette.badgeText)
                views.setViewVisibility(rowId, View.VISIBLE)
            }
        }

        // Section 3: Pending Todos (up to 2 + overflow hint)
        if (pendingTodos.isNotEmpty()) {
            views.setViewVisibility(R.id.widget_todos_box, View.VISIBLE)
            val showTopDivider = todayCourses.isNotEmpty() || upcomingExams.isNotEmpty()
            views.setViewVisibility(R.id.widget_todos_divider, if (showTopDivider) View.VISIBLE else View.GONE)
            val todoIds = listOf(R.id.widget_todo_1, R.id.widget_todo_2)
            pendingTodos.take(2).forEachIndexed { idx, todo ->
                val id = todoIds[idx]
                val line = if (todo.dueAt.isNotBlank()) "☐ ${todo.title} · ${todo.dueAt.replace('T', ' ')}" else "☐ ${todo.title}"
                views.setTextViewText(id, line)
                views.setTextColor(id, palette.primaryText)
                views.setViewVisibility(id, View.VISIBLE)
            }
            val hiddenTodos = pendingTodos.size - 2
            if (hiddenTodos > 0) {
                views.setTextViewText(R.id.widget_todo_more, "还有 ${hiddenTodos} 项未完成待办")
                views.setViewVisibility(R.id.widget_todo_more, View.VISIBLE)
            }
        }

        mgr.updateAppWidget(widgetId, views)
    }

    private fun selectPriorityCourses(courses: List<CourseRow>, budget: Int): List<CourseRow> {
        return selectPriorityCourseIndices(courses.map { it.status }, budget).map { courses[it] }
    }

    private fun buildOpenTabPendingIntent(context: Context, requestCode: Int, tab: String): PendingIntent {
        val intent = Intent(context, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
            putExtra(MainActivity.EXTRA_OPEN_TAB, tab)
        }
        return PendingIntent.getActivity(
            context, requestCode, intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
    }

    private fun hideAllSections(views: RemoteViews) {
        views.setViewVisibility(R.id.widget_courses_box, View.GONE)
        views.setViewVisibility(R.id.widget_courses_empty, View.GONE)
        views.setViewVisibility(R.id.widget_course_more, View.GONE)
        for (id in listOf(
            R.id.widget_slot_1, R.id.widget_slot_1_meta,
            R.id.widget_slot_2, R.id.widget_slot_2_meta,
            R.id.widget_slot_3, R.id.widget_slot_3_meta,
            R.id.widget_slot_4, R.id.widget_slot_4_meta
        )) {
            views.setViewVisibility(id, View.GONE)
        }
        views.setViewVisibility(R.id.widget_exams_box, View.GONE)
        views.setViewVisibility(R.id.widget_exam_1, View.GONE)
        views.setViewVisibility(R.id.widget_exam_2, View.GONE)
        views.setViewVisibility(R.id.widget_todos_box, View.GONE)
        views.setViewVisibility(R.id.widget_todo_1, View.GONE)
        views.setViewVisibility(R.id.widget_todo_2, View.GONE)
        views.setViewVisibility(R.id.widget_todo_more, View.GONE)
    }

    companion object {
        internal fun newestSnapshot(files: List<File>): File? =
            files.filter { it.isFile }.maxByOrNull { it.lastModified() }

        internal fun resolveSnapshotFile(context: Context): File? {
            val dataDir = if (android.os.Build.VERSION.SDK_INT >= 24) context.dataDir
                else File(context.applicationInfo.dataDir)
            return newestSnapshot(listOf(File(dataDir, "widget_timetable.json"), File(context.filesDir, "widget_timetable.json")))
        }


        internal fun parseMinutes(hhMm: String): Int? {
            val parts = hhMm.trim().split(":")
            if (parts.size != 2) return null
            val h = parts[0].toIntOrNull() ?: return null
            val m = parts[1].toIntOrNull() ?: return null
            if (h !in 0..23 || m !in 0..59) return null
            return h * 60 + m
        }

        internal fun parseIsoEpochDay(dateStr: String): Int? {
            val trimmed = dateStr.trim()
            val parts = trimmed.split("-")
            if (parts.size != 3) return null
            val y = parts[0].toIntOrNull() ?: return null
            val m = parts[1].toIntOrNull() ?: return null
            val d = parts[2].toIntOrNull() ?: return null
            if (m !in 1..12 || d !in 1..31) return null
            val cal = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply {
                isLenient = false
                clear()
                set(y, m - 1, d, 12, 0, 0)
            }
            return try {
                (cal.timeInMillis / 86_400_000L).toInt()
            } catch (_: IllegalArgumentException) {
                null
            }
        }

        internal fun epochDayUtcNoon(year: Int, monthZeroBased: Int, day: Int): Int {
            val cal = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply {
                clear()
                set(year, monthZeroBased, day, 12, 0, 0)
            }
            return (cal.timeInMillis / 86_400_000L).toInt()
        }

        internal fun computeTermWeek(
            startDateStr: String,
            totalWeeks: Int,
            todayEpochDay: Int
        ): Triple<Boolean, Int, Boolean> {
            val safeTotal = totalWeeks.coerceAtLeast(1)
            val startEpochDay = parseIsoEpochDay(startDateStr)
            if (startEpochDay == null) {
                return Triple(false, 0, false)
            }
            val diffDays = todayEpochDay - startEpochDay
            // Avoid Kotlin's truncate-toward-zero negative division (-1 / 7 == 0).
            val rawWeek = if (diffDays < 0) 0 else (diffDays / 7 + 1)
            val inTerm = rawWeek in 1..safeTotal
            return Triple(true, rawWeek, inTerm)
        }

        internal fun selectPriorityCourseIndices(statuses: List<Int>, budget: Int): List<Int> {
            if (statuses.size <= budget) return statuses.indices.toList()
            val activeOrUpcoming = statuses.indices.filter { statuses[it] != 2 }
            val chosen = if (activeOrUpcoming.isNotEmpty()) {
                activeOrUpcoming.take(budget)
            } else {
                statuses.indices.toList().takeLast(budget)
            }
            return chosen.sorted()
        }

        fun triggerRefresh(context: Context) {
            val intent = Intent(context, WidgetRefreshReceiver::class.java)
            context.sendBroadcast(intent)
        }
    }
}

/** Private entry point for in-app and widget-button refreshes. */
class WidgetRefreshReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val mgr = AppWidgetManager.getInstance(context)
        val ids = mgr.getAppWidgetIds(ComponentName(context, TimetableWidgetProvider::class.java))
        if (ids.isNotEmpty()) TimetableWidgetProvider().onUpdate(context, mgr, ids)
    }
}
