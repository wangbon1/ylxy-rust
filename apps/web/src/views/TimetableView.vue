<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { Course, ModuleSyncStatus, TimetableData } from '../types'
import { api, downloadOrShareIcs, formatRelativeTime, formatWeeksBitmap, isCourseActiveInWeek } from '../api/client'
import {
  clonePlan, detectPlannerConflicts, emptyPlanner, parsePastedCourseText, parseWeeksExpr, planIds, readPlanner, summarizePlans,
  validPlannerCourse, writePlanner, type PlannerCourse, type PlannerState, type PlannerSlot, type PlanId,
} from '../coursePlannerStore'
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
  (e: 'open-app', id: string): void
  (e: 'toast', message: string, kind?: 'info' | 'error'): void
}>()

const planner = ref<PlannerState>(emptyPlanner())
const plannerWarning = ref('')
const plannerCanPersist = ref(false)
try {
  const loaded = readPlanner(window.localStorage)
  planner.value = loaded.state
  plannerWarning.value = loaded.warning
  plannerCanPersist.value = loaded.canPersist
} catch {
  plannerWarning.value = '无法访问本地选课存储。'
}
watch(planner, (state) => {
  if (!plannerCanPersist.value) return
  try {
    writePlanner(window.localStorage, state)
    plannerWarning.value = ''
  } catch {
    plannerWarning.value = '保存失败，当前方案仅在本次会话有效。'
  }
}, { deep: true })

const activePlan = computed(() => planner.value.plans[planner.value.activePlan])
const planAnalysis = computed(() =>
  detectPlannerConflicts(activePlan.value.courses, props.timetable.courses, activePlan.value.overlayCurrentTimetable))
const summaries = computed(() => summarizePlans(planner.value, props.timetable.courses))
const formOpen = ref(false)
const pasteOpen = ref(false)
const pasted = ref('')
const pasteMessage = ref('')
const cloneTarget = ref<PlanId>('B')
const clonePending = ref(false)
const menuProbe = ref<import('../types').JwxtMenuProbeItem[]>([])
const menuProbeBusy = ref(false)
const menuProbeMessage = ref('')
async function probeMenus() {
  if (menuProbeBusy.value) return
  menuProbeBusy.value = true
  menuProbeMessage.value = ''
  try {
    menuProbe.value = await api.probeJwxtCourseMenus()
    if (!menuProbe.value.length) menuProbeMessage.value = '未发现匹配的菜单入口。'
  } catch {
    menuProbeMessage.value = '探测失败，请检查教务登录状态。'
  } finally {
    menuProbeBusy.value = false
  }
}
watch([() => planner.value.activePlan, cloneTarget], () => { clonePending.value = false })
function blankSlot(): PlannerSlot {
  return { dayOfWeek: 1, startSection: 1, sectionSpan: 2, weeksExpr: '1-16', weeksBitmap: parseWeeksExpr('1-16') }
}
function blankCandidate(): PlannerCourse {
  return {
    id: '', courseName: '', courseCode: '', classCode: '', teacher: '', credit: 1,
    slots: [blankSlot()],
    priority: 'normal', enabled: true,
  }
}
const candidateDraft = ref<PlannerCourse>(blankCandidate())
const candidateError = ref('')
watch(() => planner.value.activePlan, () => {
  cloneTarget.value = planner.value.activePlan === 'A' ? 'B' : 'A'
  candidateDraft.value = blankCandidate()
  candidateError.value = ''
})
function saveCandidate() {
  const item = {
    ...candidateDraft.value,
    id: candidateDraft.value.id || Date.now().toString(36) + Math.random().toString(36).slice(2),
    courseName: candidateDraft.value.courseName.trim(),
    slots: candidateDraft.value.slots.map(s => ({ ...s, weeksBitmap: parseWeeksExpr(s.weeksExpr) })),
  }
  if (!validPlannerCourse(item)) {
    candidateError.value = '请检查课程名、学分、星期、节次及周次表达式。'
    return
  }
  const index = activePlan.value.courses.findIndex(c => c.id === item.id)
  if (index < 0) activePlan.value.courses.push(item)
  else activePlan.value.courses.splice(index, 1, item)
  candidateDraft.value = blankCandidate()
  candidateError.value = ''
  formOpen.value = false
}
function recognizePaste() {
  const result = parsePastedCourseText(pasted.value)
  candidateDraft.value = { ...result.draft, slots: result.draft.slots.length ? result.draft.slots : [blankSlot()] }
  pasteMessage.value = result.matchedFields.join('、') + '：' + result.warning
  formOpen.value = true
  pasteOpen.value = false
}
function copyPlan() {
  if (cloneTarget.value === planner.value.activePlan) return
  if (!clonePending.value) {
    clonePending.value = true
    return
  }
  clonePending.value = false
  planner.value = clonePlan(planner.value, planner.value.activePlan, cloneTarget.value)
  planner.value.activePlan = cloneTarget.value
}
function editCandidate(course: PlannerCourse) {
  candidateDraft.value = JSON.parse(JSON.stringify(course)) as PlannerCourse
  candidateError.value = ''
  formOpen.value = true
  pasteMessage.value = ''
}
function deleteCandidate(id: string) {
  activePlan.value.courses = activePlan.value.courses.filter(c => c.id !== id)
  if (candidateDraft.value.id === id) candidateDraft.value = blankCandidate()
}
async function copyCourseCode(value: string) {
  if (!value.trim()) return
  try {
    if (!navigator.clipboard?.writeText) throw new Error('clipboard unavailable')
    await navigator.clipboard.writeText(value)
  } catch {
    const field = document.createElement('textarea')
    field.value = value
    field.style.position = 'fixed'
    field.style.opacity = '0'
    document.body.appendChild(field)
    field.select()
    let copied = false
    try { copied = document.execCommand('copy') } catch { /* unavailable */ }
    field.remove()
    if (!copied) {
      emit('toast', '复制失败，请手动选择课程号复制。', 'error')
      return
    }
  }
  emit('toast', '已复制到剪贴板')
}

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
const NARROW_TIME_RAIL_WIDTH = 34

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
const reminderMinutes = ref(15)
const exportingCalendar = ref(false)
const exportMessage = ref('')

async function exportCalendar() {
  if (exportingCalendar.value || !props.timetable.term || !props.timetable.courses.length) return
  exportingCalendar.value = true
  exportMessage.value = ''
  try {
    const content = await api.exportTimetableIcs(props.timetable.term.termId, reminderMinutes.value)
    downloadOrShareIcs('ylxy-timetable.ics', content)
    exportMessage.value = '课表日历已交给下载或分享'
  } catch (err) {
    exportMessage.value = '导出失败：' + String(err)
  } finally {
    exportingCalendar.value = false
  }
}
const selectedCourse = ref<Course | null>(null)
const previewCourse = computed(() => {
  const id = selectedCourse.value?.id
  return activePlan.value.courses.find(c => c.slots.some((_, i) => id === 'planner:' + c.id + ':' + i))
})
function previewHasConflict(id: string) {
  return activePlan.value.courses.some(c => planAnalysis.value.conflictingCourseIds.includes(c.id)
    && c.slots.some((_, i) => id === 'planner:' + c.id + ':' + i))
}
const previewConflicts = computed(() => planAnalysis.value.conflicts.filter(c =>
  c.firstId === previewCourse.value?.id || (c.type === 'candidate-candidate' && c.secondId === previewCourse.value?.id)))
function disablePreview() {
  if (previewCourse.value) previewCourse.value.enabled = false
  closeCourseDetail()
}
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
  const maxEnd = gridCourses.value.reduce(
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

const gridCourses = computed<Course[]>(() => {
  const previews: Course[] = activePlan.value.showOnTimetable ? activePlan.value.courses.filter(c => c.enabled)
    .flatMap(c => c.slots.map((s, i) => ({
      id: 'planner:' + c.id + ':' + i, termId: '', name: c.courseName, teacher: c.teacher,
      location: '拟选 · ' + c.credit + ' 学分', note: '', colorIndex: 0, ...s,
    }))) : []
  return [...props.timetable.courses, ...previews]
})
const activeCourses = computed(() =>
  gridCourses.value.filter((c) => isCourseActiveInWeek(c.weeksBitmap, selectedWeek.value)),
)

const nearestActiveWeek = computed<number | null>(() => {
  if (activeCourses.value.length > 0 || gridCourses.value.length === 0) return null
  let best: number | null = null
  let bestDist = Number.POSITIVE_INFINITY
  for (let w = 1; w <= totalWeeks.value; w++) {
    if (gridCourses.value.some((c) => isCourseActiveInWeek(c.weeksBitmap, w))) {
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
    if (gridCourses.value.some((c) => c.dayOfWeek === d)) days.push(d)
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
  const base = isNarrow.value ? 0 : BASE_DAY_MIN_WIDTH
  const per = isNarrow.value ? NARROW_CONFLICT_CARD_MIN_WIDTH : CONFLICT_CARD_MIN_WIDTH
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
const accentPalette = ['#22B5AB', '#3B82F6', '#E12885', '#7C6AF6', '#10B981', '#F59E0B', '#06B6D4', '#EC4899']
const accentPaletteDark = ['#7AF2E8', '#60A5FA', '#FF5FA9', '#A78BFA', '#34D399', '#FBBF24', '#22D3EE', '#F472B6']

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
    <section class="relative overflow-hidden rounded-[28px] miku-hero miku-prism-sheen px-5 pt-4 pb-4.5 text-white">
      <MikuDecor
        variant="equalizer"
        tone="white"
        class-name="absolute right-2 bottom-0 w-44 h-16 opacity-25 pointer-events-none"
      />

      <div class="relative z-10 flex items-start justify-between gap-3">
        <div class="min-w-0 flex flex-wrap items-center gap-x-2 gap-y-1 text-[12px] text-white/85">
          <span class="truncate">{{ timetable.term?.label ?? '尚未同步学期' }}</span>
          <span class="miku-skew-tag px-2 py-0.5 bg-[#B5165B] text-white text-[12px] font-bold tabular-nums">
            <span>第 {{ timetable.currentWeek || 1 }} 周</span>
          </span>
        </div>
        <button
          type="button"
          @click="emit('sync')"
          :disabled="syncing"
          class="hero-icon-btn shrink-0 h-9 w-9 sm:w-auto sm:px-3.5 text-[13px] font-semibold"
          :aria-label="syncing ? '正在同步' : '刷新课表'"
        >
          <MikuIcons
            name="refresh"
            class-name="w-4 h-4 text-[#7AF2E8]"
            :class="syncing ? 'animate-spin' : ''"
          />
          <span class="hidden sm:inline">{{ syncing ? '同步中' : '刷新' }}</span>
        </button>
      </div>

      <div class="relative z-10 mt-3">
        <template v-if="heroCourse">
          <div class="text-[12px] font-semibold text-[#9FF7EF] flex items-center gap-1.5">
            <span
              v-if="heroCourse.phase === 'now'"
              class="w-1.5 h-1.5 rounded-full bg-[#7AF2E8] shadow-[0_0_0_3px_rgba(122,242,232,0.25)]"
            />
            {{ heroCourse.label }}
          </div>
          <h2 class="mt-0.5 text-[22px] sm:text-2xl font-bold leading-tight tracking-tight line-clamp-2">
            {{ heroCourse.course.name }}
          </h2>
          <div class="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[13px] text-white/90">
            <span class="tabular-nums font-semibold">{{ heroCourse.start }}<template v-if="heroCourse.end">–{{ heroCourse.end }}</template></span>
            <span v-if="heroCourse.course.location">{{ heroCourse.course.location }}</span>
            <span v-if="heroCourse.course.teacher" class="text-white/75">{{ heroCourse.course.teacher }}</span>
          </div>
        </template>
        <template v-else>
          <h2 class="text-[22px] sm:text-2xl font-bold leading-tight tracking-tight">
            {{ todayCourses.length > 0 ? '今天的课都上完了' : '今天没有课' }}
          </h2>
          <div class="mt-1.5 text-[13px] text-white/80">
            上次同步 {{ formatRelativeTime(lastSyncAt) }}
          </div>
        </template>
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
                ? 'bg-white/30'
                : seg.phase === 'now'
                  ? 'bg-[#7AF2E8] shadow-[0_0_8px_rgba(122,242,232,0.7)]'
                  : heroCourse && seg.course.id === heroCourse.course.id
                    ? 'bg-white'
                    : 'bg-white/55'
            "
          />
        </div>
        <div class="mt-1.5 text-[12px] text-white/75 tabular-nums">
          今日 {{ todayTimeline.length }} 节课，已上 {{ todayDoneCount }} 节
        </div>
      </div>
    </section>

    <div class="flex flex-wrap items-center gap-2">
      <label class="flex items-center gap-1 text-[13px]">
        课前提醒
        <select v-model.number="reminderMinutes" class="chip" aria-label="课前提醒时间">
          <option :value="0">不提醒</option>
          <option :value="10">10分</option>
          <option :value="15">15分</option>
          <option :value="30">30分</option>
        </select>
      </label>
      <button type="button" class="chip disabled:opacity-40" @click="exportCalendar"
        :disabled="exportingCalendar || !timetable.term || !timetable.courses.length">
        {{ exportingCalendar ? '正在导出' : '导出日历' }}
      </button>
      <span v-if="exportMessage" role="status" class="text-[12px] break-words">{{ exportMessage }}</span>
    </div>
    <details class="glass-panel rounded-3xl p-4 min-w-0">
      <summary class="cursor-pointer font-semibold">选课辅助沙盒</summary>
      <div class="mt-3 space-y-3 min-w-0">
        <div class="rounded-2xl border border-[#39C5BB]/25 p-3 space-y-3 min-w-0">
          <h3 class="font-semibold">选课快捷栏</h3>
          <div class="flex flex-wrap gap-2">
            <button v-for="s in summaries" :key="s.id" type="button" class="chip" :class="planner.activePlan === s.id ? 'miku-btn-primary' : ''" :aria-pressed="planner.activePlan === s.id" @click="planner.activePlan = s.id">
              方案 {{ s.id }} · {{ s.count }} 门 / {{ s.totalCredits }} 学分 / {{ s.conflicts }} 冲突
            </button>
          </div>
          <div class="flex flex-wrap gap-2">
            <button type="button" class="miku-btn-primary rounded-xl px-3 py-2" @click="emit('open-app', 'builtin:jwxt')">打开官方教务系统</button>
            <button type="button" class="chip" @click="formOpen = !formOpen; if (formOpen) { candidateDraft = blankCandidate(); candidateError = ''; pasteMessage = '' }">+ 添加课程</button>
            <button type="button" class="chip" @click="pasteOpen = !pasteOpen">粘贴识别</button>
            <select v-model="cloneTarget" aria-label="复制目标方案" class="glass-input rounded-xl p-2 min-w-0">
              <option v-for="id in planIds.filter(id => id !== planner.activePlan)" :key="id" :value="id">方案 {{ id }}</option>
            </select>
            <button v-if="!clonePending" type="button" class="chip" :disabled="cloneTarget === planner.activePlan" @click="copyPlan">复制到备选方案</button>
            <template v-else>
              <button type="button" class="chip text-[#B5165B]" @click="copyPlan">确认覆盖方案 {{ cloneTarget }}</button>
              <button type="button" class="chip" @click="clonePending = false">取消</button>
            </template>
          </div>
          <div class="flex flex-wrap gap-3 text-sm">
            <label class="flex items-center gap-2"><input v-model="activePlan.showOnTimetable" type="checkbox" />课表预览</label>
            <label class="flex items-center gap-2"><input v-model="activePlan.overlayCurrentTimetable" type="checkbox" />叠加当前课表检测冲突</label>
          </div>
          <p class="text-xs">纯本地排课；请在官方教务系统手动选课。</p>
          <div class="space-y-2 min-w-0">
            <div class="flex flex-wrap gap-2">
              <button type="button" class="chip" :disabled="menuProbeBusy" @click="probeMenus">检测教务开课/选课入口</button>
              <button v-if="menuProbe.length" type="button" class="chip" @click="copyCourseCode(menuProbe.map(m => m.title + ' · ' + m.gnmkdm + ' · ' + m.path).join('\n'))">复制脱敏结果</button>
            </div>
            <p v-if="menuProbeMessage" role="status" class="text-sm">{{ menuProbeMessage }}</p>
            <ul class="space-y-1 text-sm break-words">
              <li v-for="m in menuProbe" :key="m.gnmkdm + m.path">{{ m.title }} · {{ m.gnmkdm }} · {{ m.path }}</li>
            </ul>
          </div>
          <p v-if="plannerWarning" role="alert" class="text-sm text-[#B5165B]">{{ plannerWarning }}</p>
        </div>
        <div v-for="course in activePlan.courses" :key="course.id" class="rounded-xl border border-[#39C5BB]/25 p-3 space-y-2 min-w-0">
          <label class="flex items-center gap-2 min-w-0 text-sm">
            <input v-model="course.enabled" type="checkbox" />
            <span class="break-words font-semibold">{{ course.courseName }}</span>
            <span v-if="planAnalysis.conflictingCourseIds.includes(course.id)" class="text-[#E12885]">冲突</span>
          </label>
          <p class="text-xs break-words">{{ course.credit }} 学分 · 教师 {{ course.teacher || '--' }} · 优先级 {{ ({ high: '高', normal: '普通', backup: '备选' })[course.priority] }}</p>
          <p v-for="(slot, i) in course.slots" :key="i" class="text-xs break-words">周{{ dayLabels[slot.dayOfWeek - 1] }} · 第 {{ slot.startSection }}–{{ slot.startSection + slot.sectionSpan - 1 }} 节 · {{ slot.weeksExpr }}</p>
          <div class="flex flex-wrap gap-2">
            <button type="button" class="chip disabled:opacity-40" :disabled="!course.courseCode" @click="copyCourseCode(course.courseCode)">复制课号</button>
            <button type="button" class="chip disabled:opacity-40" :disabled="!course.classCode" @click="copyCourseCode(course.classCode)">复制班号</button>
            <button type="button" class="chip" @click="editCandidate(course)">编辑</button>
            <button type="button" class="chip" @click="deleteCandidate(course.id)">删除</button>
          </div>
        </div>
        <ul v-if="planAnalysis.conflicts.length" class="space-y-1 text-sm min-w-0">
          <li v-for="(c, i) in planAnalysis.conflicts" :key="i" class="rounded-xl bg-[#E12885]/12 p-2 break-words">{{ c.firstName }}（候选课）与 {{ c.secondName }}（{{ c.type === 'candidate-timetable' ? '当前课表' : '候选课' }}）· 周{{ dayLabels[c.dayOfWeek - 1] }} 第 {{ c.startSection }}–{{ c.endSection }} 节 · 第 {{ c.overlappingWeeks.join('、') }} 周</li>
        </ul>
        <form v-if="pasteOpen" class="space-y-2 min-w-0" @submit.prevent="recognizePaste">
          <label class="text-sm">粘贴教务课程文本<textarea v-model="pasted" required class="glass-input rounded-xl p-2 w-full min-w-0" rows="4" /></label>
          <button type="submit" class="chip">识别并填写草稿</button>
        </form>
        <form v-if="formOpen" class="grid gap-2 min-w-0 sm:grid-cols-2" @submit.prevent="saveCandidate">
          <p v-if="pasteMessage" role="status" class="text-sm break-words sm:col-span-2">{{ pasteMessage }}</p>
          <label class="min-w-0 text-sm">课程名<input v-model="candidateDraft.courseName" required class="glass-input rounded-xl p-2 w-full min-w-0" /></label>
          <label class="min-w-0 text-sm">教师<input v-model="candidateDraft.teacher" class="glass-input rounded-xl p-2 w-full min-w-0" /></label>
          <label class="min-w-0 text-sm">课程号<input v-model="candidateDraft.courseCode" class="glass-input rounded-xl p-2 w-full min-w-0" /></label>
          <label class="min-w-0 text-sm">教学班号<input v-model="candidateDraft.classCode" class="glass-input rounded-xl p-2 w-full min-w-0" /></label>
          <label class="min-w-0 text-sm">学分<input v-model.number="candidateDraft.credit" type="number" min="0" max="30" step="any" required class="glass-input rounded-xl p-2 w-full min-w-0" /></label>
          <label class="min-w-0 text-sm">优先级<select v-model="candidateDraft.priority" class="glass-input rounded-xl p-2 w-full min-w-0"><option value="high">高</option><option value="normal">普通</option><option value="backup">备选</option></select></label>
          <div v-for="(slot, i) in candidateDraft.slots" :key="i" class="space-y-2 rounded-xl border border-[#39C5BB]/25 p-2 min-w-0 sm:col-span-2">
            <div class="flex flex-wrap justify-between gap-2"><span>时间段 {{ i + 1 }}</span><button v-if="candidateDraft.slots.length > 1" type="button" class="chip" @click="candidateDraft.slots.splice(i, 1)">删除单段</button></div>
            <div class="grid grid-cols-2 gap-2 min-w-0">
              <label class="min-w-0 text-sm">星期<select v-model.number="slot.dayOfWeek" class="glass-input rounded-xl p-2 w-full min-w-0"><option v-for="(day, index) in dayLabels" :key="day" :value="index + 1">周{{ day }}</option></select></label>
              <label class="min-w-0 text-sm">周次<input v-model="slot.weeksExpr" required class="glass-input rounded-xl p-2 w-full min-w-0" /></label>
              <label class="min-w-0 text-sm">起始节次<input v-model.number="slot.startSection" type="number" min="1" max="14" required class="glass-input rounded-xl p-2 w-full min-w-0" /></label>
              <label class="min-w-0 text-sm">连续节数<input v-model.number="slot.sectionSpan" type="number" min="1" max="6" required class="glass-input rounded-xl p-2 w-full min-w-0" /></label>
            </div>
            <div class="flex flex-wrap gap-1"><button v-for="start in [1, 3, 5, 7, 9]" :key="start" type="button" class="chip" @click="slot.startSection = start; slot.sectionSpan = 2">{{ start }}-{{ start + 1 }}节</button></div>
            <div class="flex flex-wrap gap-1"><button v-for="expr in ['1-16周', '1-15(单)', '2-16(双)', '1-8周', '9-16周']" :key="expr" type="button" class="chip" @click="slot.weeksExpr = expr">{{ expr }}</button></div>
          </div>
          <div class="flex flex-wrap gap-2 sm:col-span-2">
            <button v-if="candidateDraft.slots.length < 4" type="button" class="chip" @click="candidateDraft.slots.push(blankSlot())">+ 添加上课时间段</button>
            <button type="submit" class="miku-btn-primary rounded-xl px-3 py-2">{{ candidateDraft.id ? '保存修改' : '添加候选课' }}</button>
            <button type="button" class="chip" @click="formOpen = false">取消</button>
          </div>
          <p v-if="candidateError" role="alert" class="text-sm text-[#B5165B]">{{ candidateError }}</p>
        </form>
      </div>
    </details>

    <!-- Week switcher -->
    <div class="flex items-center justify-between gap-2">
      <div class="seg items-center">
        <button
          type="button"
          @click="selectedWeek = Math.max(1, selectedWeek - 1)"
          :disabled="selectedWeek <= 1"
          class="w-8 h-8 rounded-full flex items-center justify-center text-lg leading-none text-[#0A6363] dark:text-[#7AF2E8] hover:bg-white/70 dark:hover:bg-white/8 disabled:opacity-35 cursor-pointer transition-colors"
          aria-label="上一周"
        >
          ‹
        </button>
        <div class="px-2 min-w-[86px] text-center text-[14px] font-bold tabular-nums flex items-center justify-center gap-1.5">
          <span>第 {{ selectedWeek }} 周</span>
          <span
            v-if="selectedWeek === timetable.currentWeek"
            class="w-1.5 h-1.5 rounded-full bg-[#E12885]"
            title="本周"
          />
        </div>
        <button
          type="button"
          @click="selectedWeek = Math.min(totalWeeks, selectedWeek + 1)"
          :disabled="selectedWeek >= totalWeeks"
          class="w-8 h-8 rounded-full flex items-center justify-center text-lg leading-none text-[#0A6363] dark:text-[#7AF2E8] hover:bg-white/70 dark:hover:bg-white/8 disabled:opacity-35 cursor-pointer transition-colors"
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
        <span v-else class="text-[12px] text-[#3B5B64] dark:text-[#9CC7CC] tabular-nums whitespace-nowrap px-1">
          <template v-if="activeCourses.some(c => c.id.startsWith('planner:'))">本周 {{ activeCourses.filter(c => !c.id.startsWith('planner:')).length }} 门真实课 · {{ activeCourses.filter(c => c.id.startsWith('planner:')).length }} 段拟选</template>
          <template v-else>本周 {{ activeCourses.length }} 门课</template>
        </span>
      </div>
    </div>

    <!-- Timetable Sync Warning (Degraded / Cached) -->
    <div
      v-if="timetableStatus"
      class="overflow-hidden glass-panel rounded-2xl border-l-[3px] border-l-[#B5165B] px-4 py-2.5 flex items-start gap-2.5 text-[12px] text-[#6B133A] dark:text-[#FFD1E5]"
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
      class="glass-panel rounded-2xl px-4 py-2.5 flex flex-wrap items-center justify-between gap-2 text-[12px] text-[#23434C] dark:text-[#CBEAE8]"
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

    <div v-if="gridOverflows" class="text-[12px] text-[#3B5B64] dark:text-[#9CC7CC] px-1">
      有时间冲突的日期已加宽，左右滑动查看
    </div>

    <!-- Weekly Timetable Grid (overlap-safe adaptive columns per day) -->
    <div class="glass-panel rounded-3xl overflow-x-auto">
      <div :style="{ minWidth: `${gridMinWidth}px` }">
        <!-- Day Headers -->
        <div
          class="grid border-b border-[#39C5BB]/20 dark:border-[#7AF2E8]/14"
          :style="{ gridTemplateColumns }"
        >
          <div />
          <div
            v-for="d in visibleDays"
            :key="'head-' + d"
            class="relative py-2 text-center"
            :class="isTodayLane(d) ? 'text-[#0A6363] dark:text-[#7AF2E8]' : 'text-[#11252C] dark:text-[#EAFBF9]'"
          >
            <div class="text-[13px] font-semibold leading-tight">
              <span class="hidden sm:inline">周</span>{{ dayLabels[d - 1] }}
            </div>
            <div
              class="mx-auto mt-0.5 text-[11px] leading-[18px] tabular-nums"
              :class="
                isTodayLane(d)
                  ? 'w-fit px-1.5 rounded-full bg-[#0A6363] text-white dark:bg-[#7AF2E8] dark:text-[#062026] font-semibold'
                  : 'text-[#3B5B64] dark:text-[#9CC7CC]'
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
              <span class="text-[12px] font-bold text-[#11252C] dark:text-[#EAFBF9]">{{ s.section }}</span>
              <span class="text-[10px] text-[#3B5B64] dark:text-[#9CC7CC]">{{ s.start }}</span>
            </div>
          </div>

          <!-- Day Lanes -->
          <div
            v-for="d in visibleDays"
            :key="'day-' + d"
            class="relative"
            :class="isTodayLane(d) ? 'bg-[#39C5BB]/7 dark:bg-[#7AF2E8]/5' : ''"
          >
            <div
              v-for="s in sections"
              :key="`line-${d}-${s.section}`"
              class="border-t border-dashed border-[#39C5BB]/14 dark:border-[#7AF2E8]/9 first:border-t-0"
              :class="s.section === 5 || s.section === 9 ? 'border-solid! border-[#39C5BB]/22! dark:border-[#7AF2E8]/14!' : ''"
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
                item.course.id.startsWith('planner:') ? 'border-dashed border-[#39C5BB] bg-[#39C5BB]/20' : '',
                previewHasConflict(item.course.id) ? 'ring-2 ring-[#E12885]' : '',
                item.hasConflict ? 'ring-1 ring-[#E12885]/70' : '',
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
                v-if="item.course.id.startsWith('planner:')"
                class="text-[10px] font-semibold pl-1"
              >拟选 <span v-if="previewHasConflict(item.course.id)" class="text-[#E12885]">冲突</span></span>
              <span
                v-if="item.hasConflict"
                class="absolute top-1 right-1 w-1.5 h-1.5 rounded-full bg-[#E12885]"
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
        class="fixed inset-0 z-[60] bg-[#07141E]/48 backdrop-blur-[3px] flex items-end sm:items-center justify-center sm:p-4 miku-fade-in"
        @click.self="closeCourseDetail"
      >
        <div
          ref="modalDialogEl"
          role="dialog"
          aria-modal="true"
          aria-labelledby="course-modal-title"
          tabindex="-1"
          class="relative overflow-hidden glass-panel w-full sm:max-w-sm rounded-t-[28px] sm:rounded-3xl px-5 pt-3 sm:pt-5 sheet-safe-bottom sm:pb-5 shadow-2xl focus:outline-none miku-sheet-in text-[#11252C] dark:text-[#EAFBF9]"
        >
          <div class="sm:hidden mx-auto mb-3 h-1 w-10 rounded-full bg-[#3B5B64]/25 dark:bg-[#9CC7CC]/30" aria-hidden="true" />

          <div class="flex items-start justify-between gap-3">
            <div class="min-w-0 flex gap-3">
              <span
                class="course-accent mt-1 w-1 self-stretch rounded-full shrink-0"
                :style="courseAccent(selectedCourse)"
                aria-hidden="true"
              />
              <div class="min-w-0">
                <h3 id="course-modal-title" class="text-lg font-bold leading-snug">{{ selectedCourse.name }}</h3>
                <div class="mt-1 text-[13px] text-[#3B5B64] dark:text-[#9CC7CC] tabular-nums">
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
              class="w-9 h-9 rounded-full bg-[#0A6363]/8 dark:bg-white/8 hover:bg-[#0A6363]/14 dark:hover:bg-white/14 text-[#3B5B64] dark:text-[#9CC7CC] flex items-center justify-center cursor-pointer shrink-0 transition-colors"
              aria-label="关闭课程详情"
            >
              ✕
            </button>
          </div>

          <dl class="mt-4 rounded-2xl bg-white/55 dark:bg-white/5 border border-[#39C5BB]/16 dark:border-[#7AF2E8]/10 text-[14px]">
            <div class="list-row flex justify-between gap-4 px-4 py-3">
              <dt class="text-[#3B5B64] dark:text-[#9CC7CC] shrink-0">地点</dt>
              <dd class="font-semibold text-right">{{ selectedCourse.location || '--' }}</dd>
            </div>
            <div class="list-row flex justify-between gap-4 px-4 py-3">
              <dt class="text-[#3B5B64] dark:text-[#9CC7CC] shrink-0">教师</dt>
              <dd class="font-semibold text-right">{{ selectedCourse.teacher || '--' }}</dd>
            </div>
            <div class="list-row flex justify-between gap-4 px-4 py-3">
              <dt class="text-[#3B5B64] dark:text-[#9CC7CC] shrink-0">周次</dt>
              <dd class="font-semibold text-right tabular-nums">{{ formatWeeksBitmap(selectedCourse.weeksBitmap) }}</dd>
            </div>
            <div v-if="selectedCourse.note" class="list-row flex justify-between gap-4 px-4 py-3">
              <dt class="text-[#3B5B64] dark:text-[#9CC7CC] shrink-0">备注</dt>
              <dd class="font-medium text-right">{{ selectedCourse.note }}</dd>
            </div>
          </dl>

          <div v-if="previewCourse" class="mt-4 space-y-2 text-sm break-words">
            <p>拟选 · 课程号 {{ previewCourse.courseCode || '--' }} · 教学班号 {{ previewCourse.classCode || '--' }}</p>
            <p>优先级 {{ ({ high: '高', normal: '普通', backup: '备选' })[previewCourse.priority] }}</p>
            <p v-for="(c, i) in previewConflicts" :key="i" class="text-[#E12885]">冲突：{{ c.firstName }} 与 {{ c.secondName }} · 周{{ dayLabels[c.dayOfWeek - 1] }} 第 {{ c.startSection }}–{{ c.endSection }} 节</p>
            <div class="flex flex-wrap gap-2">
              <button type="button" class="chip" :disabled="!previewCourse.courseCode" @click="copyCourseCode(previewCourse.courseCode)">复制课程号</button>
              <button type="button" class="chip" :disabled="!previewCourse.classCode" @click="copyCourseCode(previewCourse.classCode)">复制教学班号</button>
              <button type="button" class="chip" @click="disablePreview">在当前方案中停用</button>
            </div>
          </div>

          <div v-if="conflictingCourses.length > 0" class="mt-4 space-y-2">
            <div class="text-[12px] font-semibold text-[#A61458] dark:text-[#FF99C8]">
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
