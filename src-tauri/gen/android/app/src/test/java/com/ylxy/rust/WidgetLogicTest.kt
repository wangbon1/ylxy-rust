package com.ylxy.rust

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class WidgetLogicTest {
    @Test
    fun newestSnapshot_selectsExistingMostRecentFile() {
        val dir = java.nio.file.Files.createTempDirectory("widget-test").toFile()
        try {
            val data = java.io.File(dir, "data")
            val files = java.io.File(dir, "files")
            assertNull(TimetableWidgetProvider.newestSnapshot(listOf(data, files)))
            data.writeText("data")
            data.setLastModified(1000)
            assertEquals(data, TimetableWidgetProvider.newestSnapshot(listOf(data, files)))
            files.writeText("files")
            files.setLastModified(2000)
            assertEquals(files, TimetableWidgetProvider.newestSnapshot(listOf(data, files)))
            data.setLastModified(3000)
            assertEquals(data, TimetableWidgetProvider.newestSnapshot(listOf(data, files)))
        } finally {
            dir.deleteRecursively()
        }
    }


    @Test
    fun computeTermWeek_handlesPreTermDatesWithoutTruncatingToWeekOne() {
        val start = TimetableWidgetProvider.parseIsoEpochDay("2026-09-07")!!
        val (hasStart1, rawWeek1, inTerm1) = TimetableWidgetProvider.computeTermWeek("2026-09-07", 18, start - 1)
        assertTrue(hasStart1)
        assertEquals(0, rawWeek1)
        assertFalse(inTerm1)

        val (hasStart7, rawWeek7, inTerm7) = TimetableWidgetProvider.computeTermWeek("2026-09-07", 18, start - 7)
        assertTrue(hasStart7)
        assertEquals(0, rawWeek7)
        assertFalse(inTerm7)
    }

    @Test
    fun computeTermWeek_handlesInTermAndPostTermBoundaries() {
        val start = TimetableWidgetProvider.parseIsoEpochDay("2026-09-07")!!
        assertEquals(Triple(true, 1, true), TimetableWidgetProvider.computeTermWeek("2026-09-07", 18, start))
        assertEquals(Triple(true, 2, true), TimetableWidgetProvider.computeTermWeek("2026-09-07", 18, start + 7))
        assertEquals(Triple(true, 18, true), TimetableWidgetProvider.computeTermWeek("2026-09-07", 18, start + 18 * 7 - 1))
        assertEquals(Triple(true, 19, false), TimetableWidgetProvider.computeTermWeek("2026-09-07", 18, start + 18 * 7))
        assertEquals(Triple(false, 0, false), TimetableWidgetProvider.computeTermWeek("", 18, start))
    }

    @Test
    fun parseIsoEpochDay_rejectsInvalidDates() {
        assertNull(TimetableWidgetProvider.parseIsoEpochDay("2026-02-30"))
        assertNull(TimetableWidgetProvider.parseIsoEpochDay(""))
        assertNull(TimetableWidgetProvider.parseIsoEpochDay("bad"))
        assertEquals(
            TimetableWidgetProvider.epochDayUtcNoon(2026, 8, 7),
            TimetableWidgetProvider.parseIsoEpochDay("2026-09-07")
        )
    }

    @Test
    fun parseMinutes_validatesClockRange() {
        assertEquals(510, TimetableWidgetProvider.parseMinutes("08:30"))
        assertEquals(0, TimetableWidgetProvider.parseMinutes("00:00"))
        assertEquals(1439, TimetableWidgetProvider.parseMinutes("23:59"))
        assertNull(TimetableWidgetProvider.parseMinutes("25:00"))
        assertNull(TimetableWidgetProvider.parseMinutes("12:60"))
        assertNull(TimetableWidgetProvider.parseMinutes("bad"))
    }

    @Test
    fun selectPriorityCourseIndices_prefersOngoingAndUpcomingOverFinished() {
        // 5 courses: first 2 finished, 1 ongoing, 2 upcoming; budget 3
        assertEquals(
            listOf(2, 3, 4),
            TimetableWidgetProvider.selectPriorityCourseIndices(listOf(2, 2, 0, 1, 1), 3)
        )
        // All finished -> keep last `budget` courses
        assertEquals(
            listOf(2, 3, 4),
            TimetableWidgetProvider.selectPriorityCourseIndices(listOf(2, 2, 2, 2, 2), 3)
        )
        // Fits within budget -> preserve all in original order
        assertEquals(
            listOf(0, 1, 2),
            TimetableWidgetProvider.selectPriorityCourseIndices(listOf(2, 0, 1), 3)
        )
    }

    @Test
    fun layoutSpec_usesActualSizeThresholds() {
        assertEquals(0,TimetableWidgetProvider.layoutSpec(180,110).kind)
        assertEquals(0,TimetableWidgetProvider.layoutSpec(239,180).kind)
        assertEquals(1,TimetableWidgetProvider.layoutSpec(250,180).kind)
        assertEquals(1,TimetableWidgetProvider.layoutSpec(360,180).kind)
        assertEquals(2,TimetableWidgetProvider.layoutSpec(360,300).kind)
    }
    @Test
    fun layoutSpec_reducesRowsInsteadOfShrinkingLargeText() {
        assertEquals(3,TimetableWidgetProvider.layoutSpec(360,300,1f).courses)
        assertEquals(2,TimetableWidgetProvider.layoutSpec(360,300,1.3f).courses)
        assertEquals(1,TimetableWidgetProvider.layoutSpec(360,300,2f).courses)
        assertEquals(0,TimetableWidgetProvider.layoutSpec(250,180,1.3f).kind)
        assertTrue(TimetableWidgetProvider.layoutSpec(180,110,1.5f).hideMeta)
    }
    @Test
    fun snapshotAgeLabel_marksOldCacheWithoutDiscardingContent() {
        assertEquals("未同步",TimetableWidgetProvider.snapshotAgeLabel(0,100000000L))
        assertEquals("本地缓存",TimetableWidgetProvider.snapshotAgeLabel(1000,87400000L))
        assertEquals("旧缓存",TimetableWidgetProvider.snapshotAgeLabel(1000,87401000L))
        assertEquals("本地缓存",TimetableWidgetProvider.snapshotAgeLabel(100001,100000000L))
    }
}
