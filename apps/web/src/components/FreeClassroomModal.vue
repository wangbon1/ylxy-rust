<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { FreeClassroomResult, TimetableData } from '../types'
import { api } from '../api/client'
import AppIcon from './AppIcon.vue'

const props = defineProps<{
  open: boolean
  timetable: TimetableData
}>()

const emit = defineEmits<{
  (e: 'close'): void
}>()

const sectionPairs: { id: string; label: string; sections: number[] }[] = [
  { id: '1-2', label: '1-2节', sections: [1, 2] },
  { id: '3-4', label: '3-4节', sections: [3, 4] },
  { id: '5-6', label: '5-6节', sections: [5, 6] },
  { id: '7-8', label: '7-8节', sections: [7, 8] },
  { id: '9-10', label: '9-10节', sections: [9, 10] },
  { id: '11-12', label: '11-12节', sections: [11, 12] },
]
const dayOptions = [
  { value: 1, label: '周一' },
  { value: 2, label: '周二' },
  { value: 3, label: '周三' },
  { value: 4, label: '周四' },
  { value: 5, label: '周五' },
  { value: 6, label: '周六' },
  { value: 7, label: '周日' },
]

const campusOptions = [
  { value: '1', label: '校本部' },
  { value: '10', label: '科创校区' },
  { value: '4', label: '榆林师范' },
  { value: '3', label: '研究生院' },
  { value: '2', label: '绥德卫校' },
  { value: '6', label: '延安卫校' },
  { value: '7', label: '教育学院' },
  { value: '8', label: '继续教育学院' },
  { value: '9', label: '高等职业技术教育学院' },
  { value: '54F7EA664D7DBDBAE065000000000001', label: '现代农业产业学院' },
]

const dialogEl = ref<HTMLElement | null>(null)
const campusId = ref('1')
const week = ref(1)
const dayOfWeek = ref(1)
const selectedPairs = ref<string[]>(['1-2'])
const building = ref('')

const result = ref<FreeClassroomResult | null>(null)
const loading = ref(false)
const errorMsg = ref('')
const hasQueried = ref(false)

let lastTriggerEl: HTMLElement | null = null
let reqSeq = 0

const FOCUSABLE_SELECTOR = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]',
].join(',')

const isAuthError = computed(() => {
  const m = errorMsg.value.toLowerCase()
  return m.includes('登录') || m.includes('认证') || m.includes('会话') || m.includes('expired') || m.includes('401') || m.includes('302')
})

const selectedSections = computed(() => {
  const set = new Set<number>()
  for (const pairId of selectedPairs.value) {
    const pair = sectionPairs.find((p) => p.id === pairId)
    if (pair) {
      for (const s of pair.sections) set.add(s)
    }
  }
  return Array.from(set).sort((a, b) => a - b)
})

function formatErr(err: unknown): string {
  if (err instanceof Error && err.message) return err.message
  if (typeof err === 'object' && err !== null && 'message' in err) {
    const m = (err as { message?: unknown }).message
    if (typeof m === 'string' && m.trim()) return m
  }
  return String(err)
}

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
  if (el.isConnected) el.focus()
}

function close() {
  emit('close')
}

function togglePair(pairId: string) {
  if (selectedPairs.value.includes(pairId)) {
    selectedPairs.value = selectedPairs.value.filter((id) => id !== pairId)
  } else {
    selectedPairs.value = [...selectedPairs.value, pairId]
  }
}

function initDefaults() {
  const w = Number(props.timetable.currentWeek)
  week.value = Number.isInteger(w) && w >= 1 && w <= 30 ? w : 1
  const d = new Date().getDay()
  dayOfWeek.value = d === 0 ? 7 : d
}

async function runQuery() {
  const normalizedWeek = Math.trunc(Number(week.value))
  if (!Number.isFinite(normalizedWeek) || normalizedWeek < 1 || normalizedWeek > 30) {
    errorMsg.value = '周次需在 1 到 30 之间。'
    return
  }
  week.value = normalizedWeek
  if (selectedSections.value.length === 0) {
    errorMsg.value = '请至少选择一个节次时段。'
    return
  }
  hasQueried.value = true
  const seq = ++reqSeq
  loading.value = true
  errorMsg.value = ''
  try {
    const data = await api.queryFreeClassrooms({
      campusId: campusId.value,
      week: normalizedWeek,
      dayOfWeek: dayOfWeek.value,
      sections: selectedSections.value,
      building: building.value.trim() || undefined,
    })
    if (seq === reqSeq) {
      result.value = data
    }
  } catch (err) {
    if (seq === reqSeq) {
      result.value = null
      errorMsg.value = formatErr(err)
    }
  } finally {
    if (seq === reqSeq) {
      loading.value = false
    }
  }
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
      lastTriggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null
      initDefaults()
      errorMsg.value = ''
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
        aria-labelledby="free-classroom-title"
        tabindex="-1"
        class="relative glass-panel w-full sm:max-w-2xl max-h-[88vh] flex flex-col rounded-t-[28px] sm:rounded-3xl shadow-2xl focus:outline-none text-[var(--yy-text)] dark:text-[var(--yy-text)]"
      >
        <div class="sm:hidden mx-auto mt-2.5 h-1 w-10 rounded-full bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-primary-soft)] shrink-0" aria-hidden="true" />

        <!-- Header -->
        <div class="px-5 pt-3.5 sm:pt-5 pb-3 border-b border-[var(--yy-border)] dark:border-[var(--yy-border)] flex items-start justify-between gap-3 shrink-0">
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-2">
              <h2 id="free-classroom-title" class="text-lg font-bold leading-snug">空闲教室查询</h2>
              <span v-if="result?.source" class="miku-chamfer px-2 py-0.5 text-[10px] font-semibold miku-badge-teal">
                {{ result.source === 'mock' ? '离线演示数据' : '教务 V9.0 实时查询' }}
              </span>
            </div>
            <p class="mt-1 text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              按教学周、星期与节次筛选空教室；实网模式需已完成教务登录认证。
            </p>
          </div>
          <button
            type="button"
            @click="close"
            class="w-9 h-9 rounded-full bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-surface-alt)] hover:bg-[var(--yy-primary-soft)] dark:hover:bg-[var(--yy-surface-alt)] text-[var(--yy-text)] dark:text-[var(--yy-text)] flex items-center justify-center cursor-pointer shrink-0 transition-colors"
            aria-label="关闭空闲教室查询"
          >
            ✕
          </button>
        </div>

        <!-- Body -->
        <div class="px-5 py-4 space-y-4 overflow-y-auto flex-1 min-h-0">
          <form class="space-y-3" @submit.prevent="runQuery">
            <div class="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <label class="block text-xs font-semibold text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
                校区
                <select
                  v-model="campusId"
                  class="glass-input block mt-1 w-full rounded-2xl px-3.5 py-2 text-sm"
                >
                  <option v-for="c in campusOptions" :key="c.value" :value="c.value">
                    {{ c.label }}
                  </option>
                </select>
              </label>
              <label class="block text-xs font-semibold text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
                教学周（1–30）
                <input
                  v-model.number="week"
                  type="number"
                  min="1"
                  max="30"
                  class="glass-input block mt-1 w-full rounded-2xl px-3.5 py-2 text-sm tabular-nums"
                />
              </label>
              <label class="block text-xs font-semibold text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
                楼号/名称（可选）
                <input
                  v-model="building"
                  type="text"
                  maxlength="20"
                  placeholder="如：1 / E / 逸 / ZZL / NY / XH"
                  class="glass-input block mt-1 w-full rounded-2xl px-3.5 py-2 text-sm"
                />
              </label>
            </div>

            <div class="space-y-1.5">
              <div class="text-xs font-semibold text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">星期</div>
              <div class="flex flex-wrap gap-1.5">
                <button
                  v-for="d in dayOptions"
                  :key="d.value"
                  type="button"
                  class="chip"
                  :aria-pressed="dayOfWeek === d.value"
                  @click="dayOfWeek = d.value"
                >
                  {{ d.label }}
                </button>
              </div>
            </div>

            <div class="space-y-1.5">
              <div class="text-xs font-semibold text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">节次（可多选）</div>
              <div class="flex flex-wrap gap-1.5">
                <button
                  v-for="pair in sectionPairs"
                  :key="pair.id"
                  type="button"
                  class="chip tabular-nums"
                  :aria-pressed="selectedPairs.includes(pair.id)"
                  @click="togglePair(pair.id)"
                >
                  {{ pair.label }}
                </button>
              </div>
            </div>

            <div class="flex justify-end">
              <button
                type="submit"
                :disabled="loading"
                class="miku-btn-primary rounded-full px-5 py-2 text-xs font-semibold inline-flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
              >
                <AppIcon name="door" class-name="w-4 h-4 shrink-0" />
                <span>{{ loading ? '查询中…' : '查询空闲教室' }}</span>
              </button>
            </div>
          </form>

          <div v-if="loading" class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
            正在向教务系统查询空闲教室…
          </div>

          <div v-else-if="errorMsg" role="alert" class="glass-tile rounded-2xl p-4 space-y-2 border-l-[3px] border-l-[var(--yy-border)]">
            <p class="text-xs text-[var(--yy-danger)] dark:text-[var(--yy-danger)] leading-relaxed">
              {{ errorMsg }}
            </p>
            <p v-if="isAuthError" class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              当前教务会话可能已过期，请前往「设置」重新完成网页认证后再重试。
            </p>
            <button type="button" class="chip" @click="runQuery">重试</button>
          </div>

          <template v-else-if="result">
            <div class="flex flex-wrap items-center justify-between gap-2 text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] px-1 tabular-nums">
              <span>第 {{ result.week }} 周 · 周{{ ['一', '二', '三', '四', '五', '六', '日'][result.dayOfWeek - 1] }} · 节次 {{ result.sections.join(', ') }}</span>
              <span>共 {{ result.total }} 间教室</span>
            </div>
            <ul v-if="result.items.length" class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
              <li
                v-for="room in result.items"
                :key="room.roomId || room.name"
                class="glass-tile rounded-2xl p-3 space-y-1.5"
              >
                <div class="flex items-start justify-between gap-2">
                  <div class="font-semibold text-sm break-words">{{ room.name }}</div>
                  <span class="miku-chamfer px-2 py-0.5 miku-badge-teal text-[11px] font-semibold shrink-0 tabular-nums">
                    {{ room.seats }} 座
                  </span>
                </div>
                <div class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] break-words">
                  <span>{{ room.building || '教学楼未知' }}</span>
                  <span v-if="room.campus"> · {{ room.campus }}</span>
                </div>
                <div class="flex flex-wrap gap-1.5 text-[11px]">
                  <span v-if="room.category" class="px-1.5 py-0.5 rounded-md bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)]">
                    {{ room.category }}
                  </span>
                  <span v-if="room.borrowType" class="px-1.5 py-0.5 rounded-md bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)]">
                    {{ room.borrowType }}
                  </span>
                </div>
              </li>
            </ul>
            <div v-else class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              当前条件下没有符合的空闲教室，可尝试更换节次或清空教学楼筛选。
            </div>
          </template>

          <div v-else-if="!hasQueried" class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
            选择周次、星期与节次后点击「查询空闲教室」。
          </div>
        </div>

        <!-- Footer -->
        <div class="px-5 pt-3 sheet-safe-bottom sm:pb-4 border-t border-[var(--yy-border)] dark:border-[var(--yy-border)] flex justify-end shrink-0">
          <button type="button" class="chip" @click="close">关闭</button>
        </div>
      </div>
    </div>
      </Transition>
  </Teleport>
</template>
