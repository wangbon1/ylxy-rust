<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { Course, ModuleSyncStatus, TimetableData } from '../types'
import { formatRelativeTime, formatWeeksBitmap, isCourseActiveInWeek } from '../api/client'
import AppIcon from '../components/AppIcon.vue'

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

const ROW_HEIGHT_DESKTOP = 56
const ROW_HEIGHT_NARROW = 62
const BASE_DAY_MIN_WIDTH = 79
const CONFLICT_CARD_MIN_WIDTH = 72
const NARROW_CONFLICT_CARD_MIN_WIDTH = 46
const TIME_RAIL_WIDTH = 46
const NARROW_TIME_RAIL_WIDTH = 48

const narrowQuery = typeof window !== 'undefined' ? window.matchMedia('(max-width: 639px)') : null
const isNarrow = ref(narrowQuery?.matches ?? false)
const viewportWidth = ref(typeof window !== 'undefined' ? window.innerWidth : 1024)
function syncViewport() {
  isNarrow.value = narrowQuery?.matches ?? false
  viewportWidth.value = window.innerWidth
}
const ROW_HEIGHT_REF = computed(() => (isNarrow.value ? ROW_HEIGHT_NARROW : ROW_HEIGHT_DESKTOP))
const railWidth = computed(() => (isNarrow.value ? NARROW_TIME_RAIL_WIDTH : TIME_RAIL_WIDTH))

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
  window.addEventListener('resize', syncViewport)
  narrowQuery?.addEventListener?.('change', syncViewport)
  clockTimer = window.setInterval(() => (nowTick.value = Date.now()), 60_000)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', handleKeydown)
  window.removeEventListener('resize', syncViewport)
  narrowQuery?.removeEventListener?.('change', syncViewport)
  window.clearInterval(clockTimer)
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

const nowTick = ref(Date.now())
let clockTimer: number | undefined

const todayDow = computed(() => {
  const d = new Date(nowTick.value).getDay()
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


function nowHHMM(): string {
  const now = new Date(nowTick.value)
  return `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`
}

function courseSpanTimes(c: Course): { start: string; end: string } | null {
  const s = props.timetable.sectionTimes.find((t) => t.section === c.startSection)
  if (!s) return null
  const e = props.timetable.sectionTimes.find((t) => t.section === c.startSection + c.sectionSpan - 1)
  return { start: s.start, end: e?.end || s.end }
}

type TodayPhase = 'done' | 'now' | 'upcoming'
const todayTimeline = computed(() => {
  const hhmm = nowHHMM()
  return todayCourses.value.map((c) => {
    const t = courseSpanTimes(c)
    let phase: TodayPhase = 'upcoming'
    if (t && t.end && t.end <= hhmm) phase = 'done'
    else if (t && t.start <= hhmm) phase = 'now'
    return { course: c, phase, start: t?.start ?? '', end: t?.end ?? '' }
  })
})

const todayDoneCount = computed(() => todayTimeline.value.filter((x) => x.phase === 'done').length)

const heroCourse = computed(() => {
  const current = todayTimeline.value.find((x) => x.phase === 'now')
  if (current) return { ...current, label: '正在上课' }
  const next = todayTimeline.value.find((x) => x.phase === 'upcoming')
  if (next) return { ...next, label: '下一节' }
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

/** Weekend lanes only appear when the term actually schedules something on that day. */
const visibleDays = computed<number[]>(() => {
  const days = [1, 2, 3, 4, 5]
  for (const d of [6, 7]) {
    if (props.timetable.courses.some((c) => c.dayOfWeek === d)) days.push(d)
  }
  if (props.timetable.courses.length === 0) return [1, 2, 3, 4, 5, 6, 7]
  return days
})

/** Per-day peak overlap count so conflicting day lanes expand instead of crushing cards. */
const maxColsByDay = computed<number[]>(() =>
  visibleDays.value.map((d) =>
    placedByDay.value[d].reduce((max, item) => Math.max(max, item.colCount), 1),
  ),
)

const dayMinWidths = computed<number[]>(() => {
  const base = isNarrow.value ? 48 : BASE_DAY_MIN_WIDTH
  const per = isNarrow.value ? Math.max(48, NARROW_CONFLICT_CARD_MIN_WIDTH) : CONFLICT_CARD_MIN_WIDTH
  return maxColsByDay.value.map((cols) => (cols > 1 ? Math.max(base, cols * per) : base))
})

const gridMinWidth = computed(() => {
  const sum = railWidth.value + dayMinWidths.value.reduce((s, w) => s + w, 0)
  return isNarrow.value ? sum : Math.max(600, sum)
})

const gridOverflows = computed(() => isNarrow.value && gridMinWidth.value > viewportWidth.value - 28)

const gridTemplateColumns = computed(() => {
  const tracks = maxColsByDay.value.map((cols, idx) => {
    const minW = dayMinWidths.value[idx]
    const weight = cols > 1 ? Math.min(cols, 3) * 0.95 : 1
    return `minmax(${minW}px, ${weight.toFixed(2)}fr)`
  })
  return `${railWidth.value}px ${tracks.join(' ')}`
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

// Miku translucent crystal palette with a colored edge
const palette = ['yy-course-blue','yy-course-green','yy-course-blue','yy-course-green','yy-course-blue','yy-course-green','yy-course-blue','yy-course-green']
const accentPalette = ['#155FC1','#07756E','#155FC1','#07756E','#155FC1','#07756E','#155FC1','#07756E']
const accentPaletteDark = ['#8ABEFF','#6BD8C5','#8ABEFF','#6BD8C5','#8ABEFF','#6BD8C5','#8ABEFF','#6BD8C5']

function courseClass(c: Course) {
  return palette[c.colorIndex % palette.length]
}

function courseAccent(c: Course) {
  const index = ((c.colorIndex % accentPalette.length) + accentPalette.length) % accentPalette.length
  return {
    '--course-accent': accentPalette[index],
    '--course-accent-dark': accentPaletteDark[index],
  }
}

/** How many lines of course name fit in a card of this height (location keeps 1-2 lines below). */
function nameLineClamp(span: number): number {
  const h = span * ROW_HEIGHT_REF.value - 4
  const reserved = isNarrow.value ? 34 : 22
  return Math.max(2, Math.floor((h - reserved) / 15))
}

function sectionTimeLabel(startSection: number, span: number) {
  const s = props.timetable.sectionTimes.find((t) => t.section === startSection)
  const e = props.timetable.sectionTimes.find((t) => t.section === startSection + span - 1)
  if (!s) return `第${startSection}-${startSection + span - 1}节`
  return `${s.start} - ${e?.end ?? s.end}`
}

function weekDayDate(day: number): string {
  const startStr = props.timetable.term?.startDate
  if (!startStr) return ''
  const [y, m, d] = startStr.split('-').map(Number)
  const base = new Date(y, m - 1, d)
  base.setDate(base.getDate() + (selectedWeek.value - 1) * 7 + (day - 1))
  return `${base.getMonth() + 1}/${base.getDate()}`
}

function isTodayLane(day: number): boolean {
  return selectedWeek.value === props.timetable.currentWeek && todayDow.value === day
}
</script>

<template>
  <div class="ui-page space-y-3.5 sm:space-y-4">
    <!-- Today stage hero: the one loud surface on this screen -->
    <section class="relative overflow-hidden rounded-[28px] miku-hero miku-prism-sheen px-5 pt-4 pb-4.5 text-[var(--yy-text)]">


      <div class="relative z-10">
        <div class="min-w-0 flex flex-wrap items-center gap-x-2 gap-y-1 text-[12px] text-[var(--yy-text-muted)]">
          <span class="truncate">{{ timetable.term?.label ?? '尚未同步学期' }}</span>
          <span class="miku-skew-tag px-2 py-0.5 bg-[var(--yy-danger-soft)] text-[var(--yy-text)] text-[12px] font-bold tabular-nums">
            <span>第 {{ timetable.currentWeek || 1 }} 周</span>
          </span>
        </div>
      </div>

      <div class="relative z-10 mt-3 flex items-start justify-between gap-3">
        <div class="min-w-0">
        <template v-if="heroCourse">
          <div class="text-[12px] font-semibold text-[var(--yy-text-muted)] flex items-center gap-1.5">
            <span
              v-if="heroCourse.phase === 'now'"
              class="w-1.5 h-1.5 rounded-full bg-[var(--yy-primary)] shadow-[0_0_0_3px_rgba(122,242,232,0.25)]"
            />
            {{ heroCourse.label }}
          </div>
          <h2 class="mt-0.5 text-[22px] sm:text-2xl font-bold leading-tight tracking-tight line-clamp-2">
            {{ heroCourse.course.name }}
          </h2>
          <div class="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[13px] text-[var(--yy-text-muted)]">
            <span class="tabular-nums font-semibold">{{ heroCourse.start }}<template v-if="heroCourse.end">–{{ heroCourse.end }}</template></span>
            <span v-if="heroCourse.course.location">{{ heroCourse.course.location }}</span>
            <span v-if="heroCourse.course.teacher" class="text-[var(--yy-text-muted)]">{{ heroCourse.course.teacher }}</span>
          </div>
        </template>
        <template v-else>
          <h2 class="text-[22px] sm:text-2xl font-bold leading-tight tracking-tight">
            {{ todayCourses.length > 0 ? '今天的课都上完了' : '今天没有课' }}
          </h2>
          <div class="mt-1.5 text-[13px] text-[var(--yy-text-muted)]">
            上次同步 {{ formatRelativeTime(lastSyncAt) }}
          </div>
        </template>
        </div>
        <button
          type="button"
          @click="emit('sync')"
          :disabled="syncing"
          class="hero-icon-btn inline-flex items-center justify-center gap-2 shrink-0 h-9 w-9 sm:w-auto sm:px-3.5 text-[13px] font-semibold"
          :aria-label="syncing ? '正在同步' : '刷新课表'"
        >
          <AppIcon
            name="refresh"
            class-name="w-4 h-4 text-[var(--yy-primary)]"
            :class="syncing ? 'animate-spin' : ''"
          />
          <span class="hidden sm:inline">{{ syncing ? '同步中' : '刷新' }}</span>
        </button>
      </div>

      <!-- Today's rhythm: one segment per course -->
      <div v-if="todayTimeline.length > 0" class="relative z-10 mt-3.5">
        <div class="flex gap-1" aria-hidden="true">
          <span
            v-for="seg in todayTimeline"
            :key="seg.course.id"
            class="h-1.5 flex-1 rounded-full"
            :class="
              seg.phase === 'done'
                ? 'bg-[var(--yy-surface-alt)]'
                : seg.phase === 'now'
                  ? 'bg-[var(--yy-primary)] shadow-[0_0_8px_rgba(122,242,232,0.7)]'
                  : heroCourse && seg.course.id === heroCourse.course.id
                    ? 'bg-white'
                    : 'bg-[var(--yy-surface-alt)]'
            "
          />
        </div>
        <div class="mt-1.5 text-[12px] text-[var(--yy-text-muted)] tabular-nums">
          今日 {{ todayTimeline.length }} 节课，已上 {{ todayDoneCount }} 节
        </div>
      </div>
    </section>

    <!-- Week switcher -->
    <div class="flex flex-col items-stretch gap-2 sm:flex-row sm:items-center sm:justify-between">
      <div class="seg yy-week-switcher items-center justify-between">
        <button
          type="button"
          @click="selectedWeek = Math.max(1, selectedWeek - 1)"
          :disabled="selectedWeek <= 1"
          class="w-8 h-8 rounded-full flex items-center justify-center text-lg leading-none text-[var(--yy-primary)] dark:text-[var(--yy-primary)] hover:bg-[var(--yy-surface-alt)] dark:hover:bg-[var(--yy-surface-alt)] disabled:opacity-35 cursor-pointer transition-colors"
          aria-label="上一周"
        >
          ‹
        </button>
        <div class="px-2 min-w-[86px] text-center text-[14px] font-bold tabular-nums flex items-center justify-center gap-1.5">
          <span>第 {{ selectedWeek }} 周</span>
          <span
            v-if="selectedWeek === timetable.currentWeek"
            class="w-1.5 h-1.5 rounded-full bg-[var(--yy-danger-soft)]"
            title="本周"
          />
        </div>
        <button
          type="button"
          @click="selectedWeek = Math.min(totalWeeks, selectedWeek + 1)"
          :disabled="selectedWeek >= totalWeeks"
          class="w-8 h-8 rounded-full flex items-center justify-center text-lg leading-none text-[var(--yy-primary)] dark:text-[var(--yy-primary)] hover:bg-[var(--yy-surface-alt)] dark:hover:bg-[var(--yy-surface-alt)] disabled:opacity-35 cursor-pointer transition-colors"
          aria-label="下一周"
        >
          ›
        </button>
      </div>

      <div class="flex items-center gap-1.5 min-w-0">
        <button
          type="button"
          v-if="selectedWeek !== timetable.currentWeek"
          @click="selectedWeek = timetable.currentWeek || 1"
          class="chip"
          aria-pressed="true"
        >
          回到本周
        </button>
        <span
          v-else-if="conflictCount > 0"
          class="text-[12px] px-2.5 py-1 rounded-full miku-badge-pink font-semibold whitespace-nowrap"
          :title="`${conflictCount} 门课程时间重叠，已并排显示`"
        >
          {{ conflictCount }} 门时间冲突
        </span>
        <span v-else class="text-[12px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] tabular-nums whitespace-nowrap px-1">
          本周 {{ activeCourses.length }} 门课
        </span>
      </div>
    </div>

    <!-- Timetable Sync Warning (Degraded / Cached) -->
    <div
      v-if="timetableStatus"
      class="overflow-hidden glass-panel rounded-2xl border-l-[3px] border-l-[var(--yy-border)] px-4 py-2.5 flex items-start gap-2.5 text-[12px] text-[var(--yy-danger)] dark:text-[var(--yy-danger)]"
    >
      <AppIcon name="shield" class-name="w-4 h-4 shrink-0 mt-0.5 text-[var(--yy-danger)] dark:text-[var(--yy-danger)]" />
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
      class="glass-panel rounded-2xl px-4 py-2.5 flex flex-wrap items-center justify-between gap-2 text-[12px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]"
    >
      <span>第 {{ selectedWeek }} 周没有排课</span>
      <button
        type="button"
        @click="selectedWeek = nearestActiveWeek"
        class="chip shrink-0"
        aria-pressed="true"
      >
        跳到第 {{ nearestActiveWeek }} 周
      </button>
    </div>

    <div v-if="gridOverflows" class="text-[12px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] px-1">
      课表宽度超过屏幕，可左右滑动查看
    </div>

    <!-- Weekly Timetable Grid (overlap-safe adaptive columns per day) -->
    <div class="glass-panel rounded-3xl overflow-x-auto">
      <div :style="{ minWidth: `${gridMinWidth}px` }">
        <!-- Day Headers -->
        <div
          class="grid border-b border-[var(--yy-border)] dark:border-[var(--yy-border)]"
          :style="{ gridTemplateColumns }"
        >
          <div />
          <div
            v-for="d in visibleDays"
            :key="'head-' + d"
            class="relative py-2 text-center"
            :class="isTodayLane(d) ? 'text-[var(--yy-primary)] dark:text-[var(--yy-primary)]' : 'text-[var(--yy-text)] dark:text-[var(--yy-text)]'"
          >
            <div class="text-[13px] font-semibold leading-tight">
              <span class="hidden sm:inline">周</span>{{ dayLabels[d - 1] }}
            </div>
            <div
              class="mx-auto mt-0.5 text-[11px] leading-[18px] tabular-nums"
              :class="
                isTodayLane(d)
                  ? 'w-fit px-1.5 rounded-full bg-[var(--yy-primary)] text-[var(--yy-on-primary)] dark:bg-[var(--yy-primary)] dark:text-[var(--yy-on-primary)] font-semibold'
                  : 'text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]'
              "
            >
              {{ weekDayDate(d) }}
            </div>
          </div>
        </div>

        <!-- Body: time rail + relative day columns -->
        <div
          class="grid"
          :style="{ gridTemplateColumns, height: `${sections.length * ROW_HEIGHT_REF}px` }"
        >
          <!-- Time Rail -->
          <div class="flex flex-col">
            <div
              v-for="s in sections"
              :key="'sec-' + s.section"
              class="flex flex-col items-center justify-center leading-tight tabular-nums"
              :style="{ height: `${ROW_HEIGHT_REF}px` }"
            >
              <span class="text-[12px] font-bold text-[var(--yy-text)] dark:text-[var(--yy-text)]">{{ s.section }}</span>
              <span class="text-[10px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">{{ s.start }}</span>
            </div>
          </div>

          <!-- Day Lanes -->
          <div
            v-for="d in visibleDays"
            :key="'day-' + d"
            class="relative"
            :class="isTodayLane(d) ? 'bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-primary-soft)]' : ''"
          >
            <div
              v-for="s in sections"
              :key="`line-${d}-${s.section}`"
              class="border-t border-dashed border-[var(--yy-border)] dark:border-[var(--yy-border)] first:border-t-0"
              :class="s.section === 5 || s.section === 9 ? 'border-solid! border-[var(--yy-border)]! dark:border-[var(--yy-border)]!' : ''"
              :style="{ height: `${ROW_HEIGHT_REF}px` }"
            />

            <button
              type="button"
              v-for="item in placedByDay[d]"
              :key="item.course.id"
              @click="openCourseDetail(item.course, $event)"
              class="absolute miku-course-card rounded-[10px] border text-left flex flex-col justify-between overflow-hidden active:scale-[0.98] cursor-pointer z-10 min-w-0"
              :class="[
                courseClass(item.course),
                isNarrow ? 'px-1 pt-1 pb-1' : 'px-1.5 py-1.5',
                item.hasConflict ? 'ring-1 ring-[var(--yy-danger)]' : '',
              ]"
              :style="{
                top: `${(item.course.startSection - 1) * ROW_HEIGHT_REF + 2}px`,
                height: `${item.course.sectionSpan * ROW_HEIGHT_REF - 4}px`,
                left: `calc(${(item.colIndex / item.colCount) * 100}% + 2px)`,
                width: `calc(${(1 / item.colCount) * 100}% - 4px)`,
              }"
            >
              <span
                class="course-accent absolute left-0 top-1.5 bottom-1.5 w-[3px] rounded-r-full"
                :style="courseAccent(item.course)"
                aria-hidden="true"
              />
              <span
                v-if="item.hasConflict"
                class="absolute top-1 right-1 w-1.5 h-1.5 rounded-full bg-[var(--yy-danger-soft)]"
                aria-hidden="true"
              />
              <div
                class="pl-1 font-semibold leading-[15px] overflow-hidden [overflow-wrap:anywhere]"
                :class="[isNarrow ? 'text-[11.5px]' : 'text-[12px]', item.hasConflict ? 'pr-2' : '']"
                :style="{
                  display: '-webkit-box',
                  WebkitBoxOrient: 'vertical',
                  WebkitLineClamp: String(nameLineClamp(item.course.sectionSpan)),
                }"
              >
                {{ item.course.name }}
              </div>
              <div
                class="pl-1 text-[10px] leading-[13px] opacity-80 [overflow-wrap:anywhere]"
                :class="isNarrow ? 'line-clamp-2' : 'truncate'"
              >
                @{{ item.course.location }}
              </div>
            </button>
          </div>
        </div>
      </div>
    </div>

    <!-- Course Detail Sheet (teleported so it layers above the mobile dock) -->
    <Teleport to="body">
      <div
        v-if="selectedCourse"
        class="fixed inset-0 z-[60] bg-[var(--yy-primary-soft)] backdrop-blur-[3px] flex items-end sm:items-center justify-center sm:p-4 miku-fade-in"
        @click.self="closeCourseDetail"
      >
        <div
          ref="modalDialogEl"
          role="dialog"
          aria-modal="true"
          aria-labelledby="course-modal-title"
          tabindex="-1"
          class="relative overflow-hidden glass-panel w-full sm:max-w-sm rounded-t-[28px] sm:rounded-3xl px-5 pt-3 sm:pt-5 sheet-safe-bottom sm:pb-5 shadow-2xl focus:outline-none miku-sheet-in text-[var(--yy-text)] dark:text-[var(--yy-text)]"
        >
          <div class="sm:hidden mx-auto mb-3 h-1 w-10 rounded-full bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-primary-soft)]" aria-hidden="true" />

          <div class="flex items-start justify-between gap-3">
            <div class="min-w-0 flex gap-3">
              <span
                class="course-accent mt-1 w-1 self-stretch rounded-full shrink-0"
                :style="courseAccent(selectedCourse)"
                aria-hidden="true"
              />
              <div class="min-w-0">
                <h3 id="course-modal-title" class="text-lg font-bold leading-snug">{{ selectedCourse.name }}</h3>
                <div class="mt-1 text-[13px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] tabular-nums">
                  周{{ dayLabels[selectedCourse.dayOfWeek - 1] }}
                  <span class="mx-1">
                    第 {{ selectedCourse.startSection }}<template v-if="selectedCourse.sectionSpan > 1">–{{ selectedCourse.startSection + selectedCourse.sectionSpan - 1 }}</template> 节
                  </span>
                  {{ sectionTimeLabel(selectedCourse.startSection, selectedCourse.sectionSpan) }}
                </div>
              </div>
            </div>
            <button
              type="button"
              @click="closeCourseDetail"
              class="w-9 h-9 rounded-full bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-surface-alt)] hover:bg-[var(--yy-primary-soft)] dark:hover:bg-[var(--yy-surface-alt)] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] flex items-center justify-center cursor-pointer shrink-0 transition-colors"
              aria-label="关闭课程详情"
            >
              ✕
            </button>
          </div>

          <dl class="mt-4 rounded-2xl bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)] border border-[var(--yy-border)] dark:border-[var(--yy-border)] text-[14px]">
            <div class="list-row flex justify-between gap-4 px-4 py-3">
              <dt class="text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] shrink-0">地点</dt>
              <dd class="font-semibold text-right">{{ selectedCourse.location || '--' }}</dd>
            </div>
            <div class="list-row flex justify-between gap-4 px-4 py-3">
              <dt class="text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] shrink-0">教师</dt>
              <dd class="font-semibold text-right">{{ selectedCourse.teacher || '--' }}</dd>
            </div>
            <div class="list-row flex justify-between gap-4 px-4 py-3">
              <dt class="text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] shrink-0">周次</dt>
              <dd class="font-semibold text-right tabular-nums">{{ formatWeeksBitmap(selectedCourse.weeksBitmap) }}</dd>
            </div>
            <div v-if="selectedCourse.note" class="list-row flex justify-between gap-4 px-4 py-3">
              <dt class="text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] shrink-0">备注</dt>
              <dd class="font-medium text-right">{{ selectedCourse.note }}</dd>
            </div>
          </dl>

          <div v-if="conflictingCourses.length > 0" class="mt-4 space-y-2">
            <div class="text-[12px] font-semibold text-[var(--yy-danger)] dark:text-[var(--yy-danger)]">
              同一时段还有 {{ conflictingCourses.length }} 门课，点击查看
            </div>
            <div class="flex flex-wrap gap-1.5">
              <button
                v-for="peer in conflictingCourses"
                :key="peer.id"
                type="button"
                @click="switchCourseDetail(peer)"
                class="px-3 py-1.5 rounded-full miku-badge-pink text-[12px] font-semibold cursor-pointer hover:brightness-95 transition max-w-full truncate"
              >
                {{ peer.name }}
              </button>
            </div>
          </div>
        </div>
      </div>
    </Teleport>
  </div>
</template>
