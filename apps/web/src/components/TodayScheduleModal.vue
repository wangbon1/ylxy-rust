<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { Exam, TimetableData, TodoItem } from '../types'
import { buildTodaySchedule } from '../servicesCatalog'
import AppIcon from './AppIcon.vue'

const props = defineProps<{
  open: boolean
  timetable: TimetableData
  exams: Exam[]
  todos: TodoItem[]
}>()

const emit = defineEmits<{
  (e: 'close'): void
  (e: 'navigate', target: 'timetable' | 'academic' | 'todos'): void
}>()

const dialogEl = ref<HTMLElement | null>(null)
const nowRef = ref(new Date())
let lastTriggerEl: HTMLElement | null = null

const weekdayLabels = ['周一', '周二', '周三', '周四', '周五', '周六', '周日']
const FOCUSABLE_SELECTOR = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]',
].join(',')

const schedule = computed(() =>
  buildTodaySchedule(props.timetable, props.exams, props.todos, nowRef.value),
)

const weekLabel = computed(() => {
  const s = schedule.value
  if (s.inTerm) return `第 ${s.currentWeek} 周`
  if (s.hasTermStart && s.currentWeek < 1) return '学期未开始'
  if (s.hasTermStart && s.currentWeek > s.totalWeeks) return '当前非教学周'
  return '未设定教学周'
})

const visibleTodos = computed(() => schedule.value.pendingTodos.slice(0, 6))
const hiddenTodoCount = computed(() => Math.max(0, schedule.value.pendingTodos.length - visibleTodos.value.length))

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

function restoreFocus() {
  if (!lastTriggerEl) return
  const el = lastTriggerEl
  lastTriggerEl = null
  if (el.isConnected) {
    el.focus()
  }
}

function close() {
  emit('close')
}

function jumpTo(target: 'timetable' | 'academic' | 'todos') {
  emit('navigate', target)
  emit('close')
}

function handleKeydown(event: KeyboardEvent) {
  if (!props.open) return
  if (event.key === 'Escape') {
    event.preventDefault()
    close()
    return
  }
  if (event.key !== 'Tab') return
  const dialog = dialogEl.value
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
  } else if (event.shiftKey && active === first) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && active === last) {
    event.preventDefault()
    first.focus()
  }
}

watch(
  () => props.open,
  async (isOpen) => {
    if (isOpen) {
      nowRef.value = new Date()
      lastTriggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null
      await nextTick()
      const dialog = dialogEl.value
      if (dialog) {
        const focusables = getFocusableElements(dialog)
        if (focusables.length > 0) focusables[0].focus()
        else dialog.focus()
      }
    } else {
      restoreFocus()
    }
  },
)

onMounted(() => {
  window.addEventListener('keydown', handleKeydown)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', handleKeydown)
  restoreFocus()
})

function sectionRangeLabel(startSection: number, sectionSpan: number): string {
  const end = startSection + Math.max(1, sectionSpan) - 1
  return end > startSection ? `第 ${startSection}–${end} 节` : `第 ${startSection} 节`
}
</script>

<template>
  <Teleport to="body">
    <Transition name="yy-modal">
    <div
      v-if="open"
      class="fixed inset-0 z-[60] bg-[var(--yy-overlay)] flex items-end sm:items-center justify-center sm:p-4"
      @click.self="close"
    >
      <div
        ref="dialogEl"
        role="dialog"
        aria-modal="true"
        aria-labelledby="today-schedule-title"
        tabindex="-1"
        class="relative glass-panel w-full sm:max-w-lg max-h-[86vh] flex flex-col rounded-t-[28px] sm:rounded-3xl shadow-2xl focus:outline-none text-[var(--yy-text)] dark:text-[var(--yy-text)]"
      >
        <div class="sm:hidden mx-auto mt-2.5 h-1 w-10 rounded-full bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-primary-soft)] shrink-0" aria-hidden="true" />

        <!-- Header -->
        <div class="px-5 pt-3.5 sm:pt-5 pb-3 border-b border-[var(--yy-border)] dark:border-[var(--yy-border)] flex items-start justify-between gap-3 shrink-0">
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-2">
              <h2 id="today-schedule-title" class="text-lg font-bold leading-snug">今日日程</h2>
              <span
                class="miku-chamfer px-2 py-0.5 text-[11px] font-semibold"
                :class="schedule.inTerm ? 'miku-badge-teal' : 'miku-badge-pink'"
              >
                {{ weekLabel }}
              </span>
            </div>
            <p class="mt-1 text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] tabular-nums">
              {{ schedule.dateStr }} · {{ weekdayLabels[schedule.weekday - 1] }}
              <span v-if="timetable.term?.label"> · {{ timetable.term.label }}</span>
            </p>
          </div>
          <button
            type="button"
            @click="close"
            class="w-9 h-9 rounded-full bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-surface-alt)] hover:bg-[var(--yy-primary-soft)] dark:hover:bg-[var(--yy-surface-alt)] text-[var(--yy-text)] dark:text-[var(--yy-text)] flex items-center justify-center cursor-pointer shrink-0 transition-colors"
            aria-label="关闭今日日程"
          >
            ✕
          </button>
        </div>

        <!-- Scrollable Body -->
        <div class="px-5 py-4 space-y-4 overflow-y-auto flex-1 min-h-0">
          <!-- Summary strip -->
          <div class="grid grid-cols-4 gap-2 text-center">
            <div class="glass-tile rounded-2xl py-2 px-1">
              <div class="text-base font-extrabold tabular-nums text-[var(--yy-primary)] dark:text-[var(--yy-primary)]">
                {{ schedule.courses.length }}
              </div>
              <div class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">今日课程</div>
            </div>
            <div class="glass-tile rounded-2xl py-2 px-1">
              <div class="text-base font-extrabold tabular-nums text-[var(--yy-danger)] dark:text-[var(--yy-danger)]">
                {{ schedule.todayExams.length }}
              </div>
              <div class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">今日考试</div>
            </div>
            <div class="glass-tile rounded-2xl py-2 px-1">
              <div class="text-base font-extrabold tabular-nums text-[var(--yy-primary)] dark:text-[var(--yy-primary)]">
                {{ schedule.upcomingExams.length }}
              </div>
              <div class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">近7天考试</div>
            </div>
            <div class="glass-tile rounded-2xl py-2 px-1">
              <div class="text-base font-extrabold tabular-nums text-[var(--yy-primary)] dark:text-[var(--yy-primary)]">
                {{ schedule.pendingTodos.length }}
              </div>
              <div class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">未完成待办</div>
            </div>
          </div>

          <!-- Courses -->
          <section class="space-y-2">
            <h3 class="section-title">今日课程</h3>
            <div v-if="!schedule.inTerm" class="glass-tile rounded-2xl p-3 text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              当前日期不在已同步学期（共 {{ schedule.totalWeeks }} 周）内，已暂停匹配今日课程。
            </div>
            <ul v-else-if="schedule.courses.length" class="space-y-2">
              <li
                v-for="item in schedule.courses"
                :key="item.course.id"
                class="glass-tile rounded-2xl p-3 flex items-start justify-between gap-3"
              >
                <div class="min-w-0 flex-1">
                  <div class="font-semibold text-sm truncate">{{ item.course.name }}</div>
                  <div class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] mt-0.5 truncate">
                    {{ item.course.location || '地点待定' }}
                    <template v-if="item.course.teacher"> · {{ item.course.teacher }}</template>
                  </div>
                </div>
                <div class="text-right shrink-0 tabular-nums">
                  <div class="text-xs font-semibold text-[var(--yy-primary)] dark:text-[var(--yy-primary)]">
                    {{ item.startTime && item.endTime ? `${item.startTime}–${item.endTime}` : sectionRangeLabel(item.course.startSection, item.course.sectionSpan) }}
                  </div>
                  <div v-if="item.startTime && item.endTime" class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
                    {{ sectionRangeLabel(item.course.startSection, item.course.sectionSpan) }}
                  </div>
                </div>
              </li>
            </ul>
            <div v-else class="glass-tile rounded-2xl p-3 text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              今天没有排课，适合自主安排复习或待办。
            </div>
          </section>

          <!-- Today & Upcoming 7-day Exams -->
          <section class="space-y-2">
            <h3 class="section-title section-title-pink">今日与近 7 天考试</h3>
            <ul v-if="schedule.todayExams.length || schedule.upcomingExams.length" class="space-y-2">
              <li
                v-for="exam in schedule.todayExams"
                :key="'today-' + exam.id"
                class="glass-tile rounded-2xl p-3 flex items-start justify-between gap-3 border-l-[3px] border-l-[var(--yy-border)]"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2">
                    <span class="font-semibold text-sm truncate">{{ exam.courseName }}</span>
                    <span class="miku-chamfer px-2 py-0.5 miku-badge-pink text-[10px] font-bold shrink-0">今天</span>
                  </div>
                  <div class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] mt-0.5 truncate">
                    {{ exam.location || '考场待定' }}
                    <template v-if="exam.seatNo"> · 座位 {{ exam.seatNo }}</template>
                  </div>
                </div>
                <span class="text-xs font-semibold text-[var(--yy-danger)] dark:text-[var(--yy-danger)] shrink-0 tabular-nums">
                  {{ exam.startTime }}–{{ exam.endTime }}
                </span>
              </li>
              <li
                v-for="exam in schedule.upcomingExams"
                :key="'upcoming-' + exam.id"
                class="glass-tile rounded-2xl p-3 flex items-start justify-between gap-3"
              >
                <div class="min-w-0 flex-1">
                  <div class="font-semibold text-sm truncate">{{ exam.courseName }}</div>
                  <div class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] mt-0.5 truncate">
                    {{ exam.location || '考场待定' }}
                    <template v-if="exam.seatNo"> · 座位 {{ exam.seatNo }}</template>
                  </div>
                </div>
                <div class="text-right shrink-0 tabular-nums">
                  <div class="text-xs font-semibold text-[var(--yy-primary)] dark:text-[var(--yy-primary)]">{{ exam.examDate }}</div>
                  <div class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">{{ exam.startTime }}–{{ exam.endTime }}</div>
                </div>
              </li>
            </ul>
            <div v-else class="glass-tile rounded-2xl p-3 text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              今日及未来 7 天暂无考试安排。
            </div>
          </section>

          <!-- Pending Todos -->
          <section class="space-y-2">
            <h3 class="section-title">未完成待办</h3>
            <ul v-if="visibleTodos.length" class="space-y-2">
              <li
                v-for="todo in visibleTodos"
                :key="todo.id"
                class="glass-tile rounded-2xl p-3 flex items-start justify-between gap-3"
              >
                <div class="min-w-0 flex-1">
                  <div class="font-semibold text-sm truncate">{{ todo.title }}</div>
                  <div v-if="todo.category" class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] mt-0.5">
                    {{ todo.category }}
                  </div>
                </div>
                <span
                  v-if="todo.dueAt"
                  class="miku-chamfer px-2 py-0.5 miku-badge-teal text-[11px] font-semibold shrink-0 tabular-nums"
                >
                  {{ todo.dueAt }}
                </span>
              </li>
            </ul>
            <div v-else class="glass-tile rounded-2xl p-3 text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              暂无未完成待办。
            </div>
            <p v-if="hiddenTodoCount > 0" class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] px-1">
              还有 {{ hiddenTodoCount }} 项未完成待办，可点击下方「待办事项」查看全部。
            </p>
          </section>
        </div>

        <!-- Quick Jump Footer -->
        <div class="px-5 pt-3 sheet-safe-bottom sm:pb-4 border-t border-[var(--yy-border)] dark:border-[var(--yy-border)] grid grid-cols-3 gap-2 shrink-0">
          <button
            type="button"
            class="glass-tile rounded-2xl py-2 px-2 text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer text-[var(--yy-primary)] dark:text-[var(--yy-primary)]"
            @click="jumpTo('timetable')"
          >
            <AppIcon name="timetable" class-name="w-4 h-4 shrink-0" />
            <span>课表</span>
          </button>
          <button
            type="button"
            class="glass-tile rounded-2xl py-2 px-2 text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer text-[var(--yy-primary)] dark:text-[var(--yy-primary)]"
            @click="jumpTo('academic')"
          >
            <AppIcon name="academic" class-name="w-4 h-4 shrink-0" />
            <span>考试与成绩</span>
          </button>
          <button
            type="button"
            class="glass-tile rounded-2xl py-2 px-2 text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer text-[var(--yy-primary)] dark:text-[var(--yy-primary)]"
            @click="jumpTo('todos')"
          >
            <AppIcon name="portal" class-name="w-4 h-4 shrink-0" />
            <span>待办事项</span>
          </button>
        </div>
      </div>
    </div>
      </Transition>
  </Teleport>
</template>
