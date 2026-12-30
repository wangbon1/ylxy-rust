<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { Course, ModuleSyncStatus, TimetableData } from '../types'
import { formatRelativeTime, formatWeeksBitmap, isCourseActiveInWeek } from '../api/client'
import MikuIcons from '../components/MikuIcons.vue'
import MikuDecor from '../components/MikuDecor.vue'

const props = defineProps<{
  timetable: TimetableData
  lastSyncAt: number | null
  syncing: boolean
  moduleStatuses?: ModuleSyncStatus[]
}>()

const timetableStatus = computed(() => {
  const st = (props.moduleStatuses ?? []).find((m) => m.module === 'timetable')
  if (!st || (st.status !== 'degraded' && st.status !== 'error')) return null
  return st
})

const emit = defineEmits<{
  (e: 'sync'): void
  (e: 'refreshWidget'): void
}>()

interface PlacedCourse {
  course: Course
  colIndex: number
  colCount: number
  hasConflict: boolean
}

const ROW_HEIGHT = 56
const BASE_DAY_MIN_WIDTH = 79
const CONFLICT_CARD_MIN_WIDTH = 72
const TIME_RAIL_WIDTH = 46

const selectedWeek = ref(props.timetable.currentWeek || 1)
const selectedCourse = ref<Course | null>(null)
const modalDialogEl = ref<HTMLElement | null>(null)
let lastTriggerEl: HTMLElement | null = null

const FOCUSABLE_SELECTOR = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]',
].join(',')

function getFocusableElements(container: HTMLElement): HTMLElement[] {
  return Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter((el) => {
    if (el.hasAttribute('disabled') || el.getAttribute('aria-hidden') === 'true') return false
    const tabIndexAttr = el.getAttribute('tabindex')
    if (tabIndexAttr !== null && Number(tabIndexAttr) < 0) return false
    if (el.hidden || el.getClientRects().length === 0) return false
    const style = window.getComputedStyle(el)
    return style.visibility !== 'hidden' && style.display !== 'none'
  })
}

function openCourseDetail(course: Course, event: Event) {
  lastTriggerEl = event.currentTarget as HTMLElement | null
  selectedCourse.value = course
}

function switchCourseDetail(course: Course) {
  selectedCourse.value = course
}

function closeCourseDetail() {
  selectedCourse.value = null
}

function handleKeydown(event: KeyboardEvent) {
  if (!selectedCourse.value) return
  if (event.key === 'Escape') {
    event.preventDefault()
    closeCourseDetail()
    return
  }
  if (event.key !== 'Tab') return

  const dialog = modalDialogEl.value
  if (!dialog) return
  const focusables = getFocusableElements(dialog)
  if (focusables.length === 0) {
    event.preventDefault()
    dialog.focus()
    return
  }

  const first = focusables[0]
  const last = focusables[focusables.length - 1]
  const active = document.activeElement as HTMLElement | null
  if (!active || !dialog.contains(active) || active === dialog) {
    event.preventDefault()
    ;(event.shiftKey ? last : first).focus()
    return
  }
  if (event.shiftKey && active === first) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && active === last) {
    event.preventDefault()
    first.focus()
  }
}

watch(selectedCourse, async (course, prev) => {
  if (course) {
    if (!prev || prev.id !== course.id) {
      await nextTick()
      const dialog = modalDialogEl.value
      if (dialog) {
        const focusables = getFocusableElements(dialog)
        if (focusables.length > 0) {
          focusables[0].focus()
        } else {
          dialog.focus()
        }
      }
    }
  } else if (lastTriggerEl) {
    const el = lastTriggerEl
    lastTriggerEl = null
    if (el.isConnected) {
      el.focus()
    }
  }
})

onMounted(() => {
  window.addEventListener('keydown', handleKeydown)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', handleKeydown)
})

watch(
  () => props.timetable.currentWeek,
  (w) => {
    if (w >= 1) selectedWeek.value = w
  },
)

const totalWeeks = computed(() => props.timetable.term?.totalWeeks ?? 18)
const dayLabels = ['一', '二', '三', '四', '五', '六', '日']
const sections = computed(() => {
  const maxEnd = props.timetable.courses.reduce(
    (m, c) => Math.max(m, c.startSection + c.sectionSpan - 1),
    10,
  )
  const result = [...props.timetable.sectionTimes]
  for (let i = result.length + 1; i <= maxEnd; i++) {
    result.push({ section: i, start: `第${i}节`, end: '' })
  }
  return result.slice(0, maxEnd)
})

const todayDow = computed(() => {
  const d = new Date().getDay()
  return d === 0 ? 7 : d
})

const todayCourses = computed(() =>
  props.timetable.courses
    .filter(
      (c) =>
        c.dayOfWeek === todayDow.value &&
        isCourseActiveInWeek(c.weeksBitmap, props.timetable.currentWeek || 1),
    )
    .sort((a, b) => a.startSection - b.startSection),
)

const nextCourse = computed(() => {
  const now = new Date()
  const hhmm = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`
  for (const c of todayCourses.value) {
    const st = props.timetable.sectionTimes.find((s) => s.section === c.startSection)
    if (st && st.start >= hhmm) return { course: c, start: st.start, end: st.end }
  }
  return null
})

const activeCourses = computed(() =>
  props.timetable.courses.filter((c) => isCourseActiveInWeek(c.weeksBitmap, selectedWeek.value)),
)

const nearestActiveWeek = computed<number | null>(() => {
  if (activeCourses.value.length > 0 || props.timetable.courses.length === 0) return null
  let best: number | null = null
  let bestDist = Number.POSITIVE_INFINITY
  for (let w = 1; w <= totalWeeks.value; w++) {
    if (props.timetable.courses.some((c) => isCourseActiveInWeek(c.weeksBitmap, w))) {
      const dist = Math.abs(w - selectedWeek.value)
      if (dist < bestDist) {
        bestDist = dist
        best = w
      }
    }
  }
  return best
})

/** Split overlapping courses on each day into side-by-side columns so no card is ever hidden. */
const placedByDay = computed<Record<number, PlacedCourse[]>>(() => {
  const result: Record<number, PlacedCourse[]> = { 1: [], 2: [], 3: [], 4: [], 5: [], 6: [], 7: [] }
  for (let d = 1; d <= 7; d++) {
    const list = activeCourses.value
      .filter((c) => c.dayOfWeek === d)
      .sort((a, b) => a.startSection - b.startSection || b.sectionSpan - a.sectionSpan)

    const clusters: Course[][] = []
    for (const c of list) {
      const cEnd = c.startSection + c.sectionSpan - 1
      const last = clusters[clusters.length - 1]
      if (last && last.some((x) => x.startSection + x.sectionSpan - 1 >= c.startSection && cEnd >= x.startSection)) {
        last.push(c)
      } else {
        clusters.push([c])
      }
    }

    for (const cluster of clusters) {
      const colEnds: number[] = []
      const placed: PlacedCourse[] = []
      for (const c of cluster) {
        const cEnd = c.startSection + c.sectionSpan - 1
        let col = colEnds.findIndex((end) => end < c.startSection)
        if (col === -1) {
          col = colEnds.length
          colEnds.push(cEnd)
        } else {
          colEnds[col] = cEnd
        }
        placed.push({ course: c, colIndex: col, colCount: 1, hasConflict: false })
      }
      const totalCols = Math.max(1, colEnds.length)
      for (const p of placed) {
        p.colCount = totalCols
        p.hasConflict = totalCols > 1
        result[d].push(p)
      }
    }
  }
  return result
})

const conflictCount = computed(() =>
  Object.values(placedByDay.value).reduce(
    (acc, list) => acc + list.filter((p) => p.hasConflict).length,
    0,
  ),
)

/** Per-day peak overlap count so conflicting day lanes expand instead of crushing cards. */
const maxColsByDay = computed<number[]>(() =>
  [1, 2, 3, 4, 5, 6, 7].map((d) =>
    placedByDay.value[d].reduce((max, item) => Math.max(max, item.colCount), 1),
  ),
)

const dayMinWidths = computed<number[]>(() =>
  maxColsByDay.value.map((cols) =>
    cols > 1 ? Math.max(BASE_DAY_MIN_WIDTH, cols * CONFLICT_CARD_MIN_WIDTH) : BASE_DAY_MIN_WIDTH,
  ),
)

const gridMinWidth = computed(() =>
  Math.max(600, TIME_RAIL_WIDTH + dayMinWidths.value.reduce((sum, w) => sum + w, 0)),
)

const gridTemplateColumns = computed(() => {
  const tracks = maxColsByDay.value.map((cols, idx) => {
    const minW = dayMinWidths.value[idx]
    const weight = cols > 1 ? Math.min(cols, 3) * 0.95 : 1
    return `minmax(${minW}px, ${weight.toFixed(2)}fr)`
  })
  return `${TIME_RAIL_WIDTH}px ${tracks.join(' ')}`
})

const conflictingCourses = computed<Course[]>(() => {
  const cur = selectedCourse.value
  if (!cur) return []
  const curEnd = cur.startSection + cur.sectionSpan - 1
  return activeCourses.value
    .filter((c) => {
      if (c.id === cur.id || c.dayOfWeek !== cur.dayOfWeek) return false
      const cEnd = c.startSection + c.sectionSpan - 1
      return c.startSection <= curEnd && cEnd >= cur.startSection
    })
    .sort((a, b) => a.startSection - b.startSection)
})

// Miku-harmonized translucent macaron-crystal palette (high AA legibility, NO backdrop-filter)
const palette = [
  'bg-[#39C5BB]/20 text-[#084546] border-white/80 border-l-[3px] border-l-[#22B5AB] dark:bg-[#39C5BB]/24 dark:text-[#DEFCFA] dark:border-[#7AF2E8]/28 dark:border-l-[#7AF2E8]',
  'bg-[#4FA8FF]/20 text-[#0F355E] border-white/80 border-l-[3px] border-l-[#3B82F6] dark:bg-[#3B82F6]/24 dark:text-[#DCEEFF] dark:border-[#93C5FD]/26 dark:border-l-[#60A5FA]',
  'bg-[#E12885]/16 text-[#68103D] border-white/80 border-l-[3px] border-l-[#E12885] dark:bg-[#E12885]/24 dark:text-[#FFDCEB] dark:border-[#FF8BC2]/28 dark:border-l-[#FF5FA9]',
  'bg-[#8B7BFF]/20 text-[#2B2066] border-white/80 border-l-[3px] border-l-[#7C6AF6] dark:bg-[#7C6AF6]/24 dark:text-[#EBE8FF] dark:border-[#C4B5FD]/26 dark:border-l-[#A78BFA]',
  'bg-[#22C58B]/20 text-[#0A4431] border-white/80 border-l-[3px] border-l-[#10B981] dark:bg-[#10B981]/24 dark:text-[#D6FCEB] dark:border-[#6EE7B7]/26 dark:border-l-[#34D399]',
  'bg-[#F59E0B]/18 text-[#5E3605] border-white/80 border-l-[3px] border-l-[#F59E0B] dark:bg-[#F59E0B]/24 dark:text-[#FEF5D4] dark:border-[#FCD34D]/26 dark:border-l-[#FBBF24]',
  'bg-[#06B6D4]/20 text-[#0B404E] border-white/80 border-l-[3px] border-l-[#06B6D4] dark:bg-[#06B6D4]/24 dark:text-[#D4FAFF] dark:border-[#67E8F9]/26 dark:border-l-[#22D3EE]',
  'bg-[#EC6AA0]/20 text-[#66193B] border-white/80 border-l-[3px] border-l-[#EC4899] dark:bg-[#EC4899]/24 dark:text-[#FDEBF5] dark:border-[#F9A8D4]/26 dark:border-l-[#F472B6]',
]

function courseClass(c: Course) {
  return palette[c.colorIndex % palette.length]
}

function sectionTimeLabel(startSection: number, span: number) {
  const s = props.timetable.sectionTimes.find((t) => t.section === startSection)
  const e = props.timetable.sectionTimes.find((t) => t.section === startSection + span - 1)
  if (!s) return `第${startSection}-${startSection + span - 1}节`
  return `${s.start} - ${e?.end ?? s.end}`
}

function weekDayDate(dayIndex: number): string {
  const startStr = props.timetable.term?.startDate
  if (!startStr) return ''
  const [y, m, d] = startStr.split('-').map(Number)
  const base = new Date(y, m - 1, d)
  base.setDate(base.getDate() + (selectedWeek.value - 1) * 7 + dayIndex)
  return `${base.getMonth() + 1}/${base.getDate()}`
}
</script>

<template>
  <div class="space-y-4">
    <!-- Today / Next Course Acrylic Stage Hero -->
    <section
      class="relative overflow-hidden rounded-3xl miku-hero miku-prism-sheen p-5 text-white flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4"
    >
      <MikuDecor
        variant="diagonal-prism"
        tone="white"
        class-name="absolute inset-y-0 right-0 w-72 h-full opacity-40"
      />
      <MikuDecor
        variant="equalizer"
        tone="white"
        class-name="absolute right-3 bottom-0 w-52 h-18 opacity-45"
      />

      <div class="relative z-10 min-w-0">
        <div class="flex flex-wrap items-center gap-2 text-xs">
          <span class="px-2.5 py-0.5 rounded-full bg-[#062B32]/55 border border-white/28 font-medium text-white">
            {{ timetable.term?.label ?? '尚未同步学期' }}
          </span>
          <span class="miku-skew-tag px-2.5 py-0.5 bg-[#B5165B] text-white text-[11px] font-semibold shadow-xs">
            <span class="inline-flex items-center gap-1.5 tabular-nums">
              <MikuDecor variant="mini-eq" tone="white" class-name="w-3 h-2.5" />
              <span>第 {{ timetable.currentWeek || 1 }} 周</span>
            </span>
          </span>
        </div>

        <div v-if="nextCourse" class="mt-2.5">
          <h2 class="text-xl font-bold tracking-tight truncate">
            下一节：{{ nextCourse.course.name }}
          </h2>
          <div class="mt-2 flex flex-wrap items-center gap-1.5 text-[11px] text-white">
            <span class="px-2.5 py-0.5 rounded-full bg-[#062B32]/52 border border-white/20 tabular-nums font-medium">
              {{ nextCourse.start }}
            </span>
            <span class="px-2.5 py-0.5 rounded-full bg-[#062B32]/52 border border-white/20 font-medium">
              {{ nextCourse.course.location }}
            </span>
            <span
              v-if="nextCourse.course.teacher"
              class="px-2.5 py-0.5 rounded-full bg-[#062B32]/52 border border-white/20 font-medium"
            >
              {{ nextCourse.course.teacher }}
            </span>
          </div>
        </div>

        <div v-else class="mt-2.5">
          <h2 class="text-xl font-bold tracking-tight">
            {{ todayCourses.length > 0 ? '今日课程已全部结束' : '今日暂无课程安排' }}
          </h2>
          <div class="mt-2 flex flex-wrap items-center gap-1.5 text-[11px] text-white">
            <span class="px-2.5 py-0.5 rounded-full bg-[#062B32]/52 border border-white/20 tabular-nums font-medium">
              今日 {{ todayCourses.length }} 节课
            </span>
            <span class="px-2.5 py-0.5 rounded-full bg-[#062B32]/52 border border-white/20 font-medium">
              上次同步 {{ formatRelativeTime(lastSyncAt) }}
            </span>
          </div>
        </div>
      </div>

      <button
        type="button"
        @click="emit('sync')"
        :disabled="syncing"
        class="relative z-10 inline-flex items-center justify-center gap-1.5 px-4 py-2 rounded-full bg-[#062B32]/72 hover:bg-[#062B32]/88 border border-[#7AF2E8]/48 text-white active:scale-95 transition text-xs font-semibold backdrop-blur-md cursor-pointer disabled:opacity-60 shrink-0 self-start sm:self-center shadow-sm"
      >
        <MikuIcons
          name="refresh"
          class-name="w-3.5 h-3.5 text-[#7AF2E8]"
          :class="syncing ? 'animate-spin' : ''"
        />
        <span>{{ syncing ? '同步中...' : '刷新课表' }}</span>
      </button>
    </section>

    <!-- Week Switcher Bar -->
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          @click="selectedWeek = Math.max(1, selectedWeek - 1)"
          class="glass-tile w-8 h-8 rounded-full flex items-center justify-center text-base font-semibold text-[#0A6363] dark:text-[#7AF2E8] cursor-pointer"
          aria-label="上一周"
        >
          ‹
        </button>
        <div class="glass-pill px-3.5 py-1.5 rounded-full text-sm font-semibold text-[#11252C] dark:text-[#EAFBF9] flex items-center gap-2 tabular-nums">
          <span>第 {{ selectedWeek }} 周</span>
          <span
            v-if="selectedWeek === timetable.currentWeek"
            class="miku-chamfer text-[10px] px-2 py-0.5 miku-badge-pink font-semibold"
          >
            本周
          </span>
        </div>
        <button
          type="button"
          @click="selectedWeek = Math.min(totalWeeks, selectedWeek + 1)"
          class="glass-tile w-8 h-8 rounded-full flex items-center justify-center text-base font-semibold text-[#0A6363] dark:text-[#7AF2E8] cursor-pointer"
          aria-label="下一周"
        >
          ›
        </button>
      </div>

      <div class="flex items-center gap-2">
        <span
          v-if="conflictCount > 0"
          class="miku-chamfer text-[11px] px-2.5 py-1 miku-badge-pink font-semibold"
        >
          {{ conflictCount }} 处时间冲突已分栏
        </span>
        <button
          type="button"
          v-if="selectedWeek !== timetable.currentWeek"
          @click="selectedWeek = timetable.currentWeek || 1"
          class="text-xs px-3 py-1.5 rounded-full miku-badge-teal font-semibold cursor-pointer hover:brightness-95 transition"
        >
          回到本周
        </button>
        <span class="glass-pill text-[11px] px-2.5 py-1 rounded-full hidden sm:inline tabular-nums">
          本周 {{ activeCourses.length }} 门课
        </span>
      </div>
    </div>

    <!-- Timetable Sync Warning (Degraded / Cached) -->
    <div
      v-if="timetableStatus"
      class="overflow-hidden glass-panel rounded-2xl border-l-[3px] border-l-[#B5165B] px-4 py-2.5 flex items-start gap-2.5 text-xs text-[#6B133A] dark:text-[#FFD1E5]"
    >
      <MikuIcons name="shield" class-name="w-4 h-4 shrink-0 mt-0.5 text-[#B5165B] dark:text-[#FF85B8]" />
      <span class="min-w-0 flex-1 leading-relaxed [overflow-wrap:anywhere]">
        <template v-if="timetableStatus.status === 'degraded'">
          {{ timetableStatus.errorMsg || '教务整学期课表不可用，当前已降级显示门户单周课表。' }}
        </template>
        <template v-else>
          课表同步失败（{{ timetableStatus.errorMsg || '未知错误' }}），已保留本地缓存。
        </template>
      </span>
    </div>

    <!-- Empty-Week Jump Hint -->
    <div
      v-if="activeCourses.length === 0 && timetable.courses.length > 0 && nearestActiveWeek !== null"
      class="glass-panel rounded-2xl px-4 py-2.5 flex flex-wrap items-center justify-between gap-2 text-xs text-[#23434C] dark:text-[#CBEAE8]"
    >
      <span>第 {{ selectedWeek }} 周暂无排课（本学期共 {{ timetable.courses.length }} 门课）</span>
      <button
        type="button"
        @click="selectedWeek = nearestActiveWeek"
        class="px-3 py-1 rounded-full miku-badge-teal font-semibold cursor-pointer hover:brightness-95 transition shrink-0"
      >
        跳到第 {{ nearestActiveWeek }} 周
      </button>
    </div>

    <!-- Mobile Scroll Hint -->
    <div class="sm:hidden text-[11px] text-[#3B5B64] dark:text-[#9CC7CC] px-1">左右滑动查看完整一周课表</div>

    <!-- Weekly Timetable Grid (overlap-safe adaptive columns per day) -->
    <div class="glass-panel rounded-3xl overflow-x-auto">
      <div :style="{ minWidth: `${gridMinWidth}px` }">
        <!-- Day Headers -->
        <div
          class="grid border-b border-[#39C5BB]/22 dark:border-[#7AF2E8]/16"
          :style="{ gridTemplateColumns }"
        >
          <div class="py-2.5 text-center text-[10px] text-[#3B5B64] dark:text-[#9CC7CC] font-semibold flex items-center justify-center">
            节次
          </div>
          <div
            v-for="(label, idx) in dayLabels"
            :key="label"
            class="relative py-2.5 text-center transition"
            :class="
              selectedWeek === timetable.currentWeek && todayDow === idx + 1
                ? 'bg-gradient-to-b from-[#39C5BB]/18 to-[#39C5BB]/6 dark:from-[#7AF2E8]/16 dark:to-[#7AF2E8]/4 text-[#0A6363] dark:text-[#7AF2E8]'
                : 'text-[#11252C] dark:text-[#EAFBF9]'
            "
          >
            <div class="text-xs font-semibold flex items-center justify-center gap-1">
              <span>周{{ label }}</span>
              <span
                v-if="selectedWeek === timetable.currentWeek && todayDow === idx + 1"
                class="w-1.5 h-1.5 rounded-full bg-[#E12885] shadow-[0_0_6px_rgba(225,40,133,0.75)]"
              />
            </div>
            <div class="text-[10px] text-[#3B5B64] dark:text-[#9CC7CC] mt-0.5 tabular-nums">
              {{ weekDayDate(idx) }}
            </div>
            <span
              v-if="selectedWeek === timetable.currentWeek && todayDow === idx + 1"
              class="absolute inset-x-3 bottom-0 h-0.5 rounded-full bg-gradient-to-r from-[#39C5BB] via-[#7AF2E8] to-[#E12885]"
            />
          </div>
        </div>

        <!-- Body: time rail + 7 relative day columns -->
        <div
          class="grid"
          :style="{ gridTemplateColumns, height: `${sections.length * ROW_HEIGHT}px` }"
        >
          <!-- Time Rail -->
          <div class="flex flex-col border-r border-[#39C5BB]/18 dark:border-[#7AF2E8]/14">
            <div
              v-for="s in sections"
              :key="'sec-' + s.section"
              class="border-b border-[#39C5BB]/12 dark:border-[#7AF2E8]/10 flex flex-col items-center justify-center text-[10px] leading-tight text-[#3B5B64] dark:text-[#9CC7CC] tabular-nums"
              :style="{ height: `${ROW_HEIGHT}px` }"
            >
              <span class="font-bold text-[#11252C] dark:text-[#EAFBF9]">{{ s.section }}</span>
              <span class="scale-90">{{ s.start }}</span>
            </div>
          </div>

          <!-- 7 Day Lanes -->
          <div
            v-for="d in 7"
            :key="'day-' + d"
            class="relative border-r border-[#39C5BB]/12 dark:border-[#7AF2E8]/10 last:border-r-0"
            :class="selectedWeek === timetable.currentWeek && todayDow === d ? 'bg-[#39C5BB]/6 dark:bg-[#7AF2E8]/5' : ''"
          >
            <div
              v-for="s in sections"
              :key="`line-${d}-${s.section}`"
              class="border-b border-[#39C5BB]/10 dark:border-[#7AF2E8]/8"
              :style="{ height: `${ROW_HEIGHT}px` }"
            />

            <button
              type="button"
              v-for="item in placedByDay[d]"
              :key="item.course.id"
              @click="openCourseDetail(item.course, $event)"
              class="absolute miku-course-card rounded-xl border text-left flex flex-col justify-between overflow-hidden active:scale-[0.98] cursor-pointer z-10 min-w-0"
              :class="[
                courseClass(item.course),
                item.hasConflict ? 'px-1.5 py-1 ring-1 ring-[#E12885]/75' : 'p-1.5',
              ]"
              :style="{
                top: `${(item.course.startSection - 1) * ROW_HEIGHT + 2}px`,
                height: `${item.course.sectionSpan * ROW_HEIGHT - 4}px`,
                left: `calc(${(item.colIndex / item.colCount) * 100}% + 2px)`,
                width: `calc(${(1 / item.colCount) * 100}% - 4px)`,
              }"
            >
              <span
                v-if="item.hasConflict"
                class="absolute top-1 right-1 w-1.5 h-1.5 rounded-full bg-[#E12885]"
                aria-hidden="true"
              />
              <div
                class="text-[11px] font-bold leading-snug line-clamp-2 [overflow-wrap:anywhere]"
                :class="item.hasConflict ? 'pr-2.5' : 'pr-1'"
              >
                {{ item.course.name }}
              </div>
              <div class="text-[10px] opacity-90 leading-tight truncate">
                @{{ item.course.location }}
              </div>
            </button>
          </div>
        </div>
      </div>
    </div>

    <!-- Course Detail Modal -->
    <div
      v-if="selectedCourse"
      class="fixed inset-0 z-50 bg-[#07141E]/44 backdrop-blur-sm flex items-end sm:items-center justify-center p-4"
      @click.self="closeCourseDetail"
    >
      <div
        ref="modalDialogEl"
        role="dialog"
        aria-modal="true"
        aria-labelledby="course-modal-title"
        tabindex="-1"
        class="relative overflow-hidden glass-panel w-full max-w-sm rounded-3xl p-5 shadow-2xl space-y-4 focus:outline-none"
      >
        <MikuDecor
          variant="stage-corner"
          tone="teal"
          class-name="absolute right-0 bottom-0 w-36 h-20 opacity-25"
        />

        <div class="relative z-10 flex items-start justify-between gap-3">
          <div>
            <h3 id="course-modal-title" class="text-lg font-bold leading-snug">{{ selectedCourse.name }}</h3>
            <div class="mt-1.5 flex flex-wrap items-center gap-1.5 text-[11px]">
              <span class="miku-chamfer px-2.5 py-0.5 miku-badge-teal font-semibold">
                周{{ dayLabels[selectedCourse.dayOfWeek - 1] }}
              </span>
              <span class="px-2 py-0.5 rounded-full glass-pill tabular-nums">
                {{ sectionTimeLabel(selectedCourse.startSection, selectedCourse.sectionSpan) }}
              </span>
            </div>
          </div>
          <button
            type="button"
            @click="closeCourseDetail"
            class="glass-tile w-8 h-8 rounded-full text-[#3B5B64] dark:text-[#9CC7CC] flex items-center justify-center cursor-pointer shrink-0"
            aria-label="关闭课程详情"
          >
            ✕
          </button>
        </div>

        <div class="relative z-10 space-y-2.5 text-sm pt-2.5 border-t border-[#39C5BB]/22 dark:border-[#7AF2E8]/16">
          <div class="flex justify-between gap-4">
            <span class="text-[#3B5B64] dark:text-[#9CC7CC]">上课地点</span>
            <span class="font-semibold text-right">{{ selectedCourse.location }}</span>
          </div>
          <div class="flex justify-between gap-4">
            <span class="text-[#3B5B64] dark:text-[#9CC7CC]">任课教师</span>
            <span class="font-semibold text-right">{{ selectedCourse.teacher }}</span>
          </div>
          <div class="flex justify-between gap-4">
            <span class="text-[#3B5B64] dark:text-[#9CC7CC]">上课周次</span>
            <span class="font-semibold text-right tabular-nums">{{ formatWeeksBitmap(selectedCourse.weeksBitmap) }}</span>
          </div>
          <div v-if="selectedCourse.note" class="flex justify-between gap-4">
            <span class="text-[#3B5B64] dark:text-[#9CC7CC] shrink-0">备注说明</span>
            <span class="font-medium text-right">{{ selectedCourse.note }}</span>
          </div>
        </div>

        <div
          v-if="conflictingCourses.length > 0"
          class="relative z-10 pt-3 border-t border-[#E12885]/22 dark:border-[#FF99C8]/20 space-y-2"
        >
          <div class="text-[11px] font-semibold text-[#A61458] dark:text-[#FF99C8]">
            同时段冲突课程（点击切换详情）
          </div>
          <div class="flex flex-wrap gap-1.5">
            <button
              v-for="peer in conflictingCourses"
              :key="peer.id"
              type="button"
              @click="switchCourseDetail(peer)"
              class="px-2.5 py-1 rounded-full miku-badge-pink text-[11px] font-semibold cursor-pointer hover:brightness-95 transition max-w-full truncate"
            >
              {{ peer.name }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
