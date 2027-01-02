<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { SchoolIntroDetail, SchoolIntroOverview } from '../types'
import { api } from '../api/client'
import AppIcon from './AppIcon.vue'

const props = defineProps<{
  open: boolean
}>()

const emit = defineEmits<{
  (e: 'close'): void
}>()

const dialogEl = ref<HTMLElement | null>(null)
const overview = ref<SchoolIntroOverview | null>(null)
const selectedType = ref<string>('')
const detail = ref<SchoolIntroDetail | null>(null)
const loadingIndex = ref(false)
const loadingDetail = ref(false)
const errorMsg = ref('')

let lastTriggerEl: HTMLElement | null = null
let indexSeq = 0
let detailSeq = 0

const FOCUSABLE_SELECTOR = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]',
].join(',')

const sourceLabel = computed(() => {
  const src = overview.value?.source || detail.value?.source
  if (!src) return ''
  return src === 'mock' ? '离线演示数据' : '移动校园公开接口 · 免登'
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

async function selectModule(moduleType: string) {
  selectedType.value = moduleType
  const seq = ++detailSeq
  loadingDetail.value = true
  errorMsg.value = ''
  try {
    const data = await api.fetchSchoolIntroModule(moduleType)
    if (seq === detailSeq) {
      detail.value = data
    }
  } catch (err) {
    if (seq === detailSeq) {
      detail.value = null
      errorMsg.value = formatErr(err)
    }
  } finally {
    if (seq === detailSeq) {
      loadingDetail.value = false
    }
  }
}

async function loadIndex() {
  const seq = ++indexSeq
  loadingIndex.value = true
  errorMsg.value = ''
  try {
    const data = await api.fetchSchoolIntro()
    if (seq !== indexSeq) return
    overview.value = data
    const initial =
      data.modules.find((m) => m.moduleType === 'school_histroy')?.moduleType
      || data.modules.find((m) => m.moduleType === 'school_motto')?.moduleType
      || data.modules[0]?.moduleType
    if (initial) {
      await selectModule(initial)
    }
  } catch (err) {
    if (seq === indexSeq) {
      errorMsg.value = formatErr(err)
    }
  } finally {
    if (seq === indexSeq) {
      loadingIndex.value = false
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
      if (!overview.value) {
        loadIndex()
      }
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
        aria-labelledby="school-intro-title"
        tabindex="-1"
        class="relative glass-panel w-full sm:max-w-2xl max-h-[86vh] flex flex-col rounded-t-[28px] sm:rounded-3xl shadow-2xl focus:outline-none text-[var(--yy-text)] dark:text-[var(--yy-text)]"
      >
        <div class="sm:hidden mx-auto mt-2.5 h-1 w-10 rounded-full bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-primary-soft)] shrink-0" aria-hidden="true" />

        <div class="px-5 pt-3.5 sm:pt-5 pb-3 border-b border-[var(--yy-border)] dark:border-[var(--yy-border)] flex items-start justify-between gap-3 shrink-0">
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-2">
              <h2 id="school-intro-title" class="text-lg font-bold leading-snug">学校简介</h2>
              <span v-if="sourceLabel" class="miku-chamfer px-2 py-0.5 text-[10px] font-semibold miku-badge-teal">
                {{ sourceLabel }}
              </span>
            </div>
            <p class="mt-1 text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              公开校情内容（校旗、学校精神、校训与学校简介），已转为纯文本安全展示。
            </p>
          </div>
          <button
            type="button"
            @click="close"
            class="w-9 h-9 rounded-full bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-surface-alt)] hover:bg-[var(--yy-primary-soft)] dark:hover:bg-[var(--yy-surface-alt)] text-[var(--yy-text)] dark:text-[var(--yy-text)] flex items-center justify-center cursor-pointer shrink-0 transition-colors"
            aria-label="关闭学校简介"
          >
            ✕
          </button>
        </div>

        <div class="px-5 py-4 space-y-4 overflow-y-auto flex-1 min-h-0">
          <div v-if="overview?.modules.length" class="flex flex-wrap gap-2">
            <button
              v-for="mod in overview.modules"
              :key="mod.moduleType"
              type="button"
              class="chip"
              :aria-pressed="selectedType === mod.moduleType"
              @click="selectModule(mod.moduleType)"
            >
              {{ mod.name }}
            </button>
          </div>

          <div v-if="loadingIndex || loadingDetail" class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
            正在加载公开校情内容…
          </div>

          <div v-else-if="errorMsg" role="alert" class="glass-tile rounded-2xl p-4 space-y-2 border-l-[3px] border-l-[var(--yy-border)]">
            <p class="text-xs text-[var(--yy-danger)] dark:text-[var(--yy-danger)] leading-relaxed">{{ errorMsg }}</p>
            <button type="button" class="chip" @click="selectedType ? selectModule(selectedType) : loadIndex()">重试</button>
          </div>

          <article v-else-if="detail" class="glass-tile rounded-2xl p-4 space-y-3">
            <div class="flex items-center gap-2">
              <AppIcon name="book" class-name="w-4 h-4 text-[var(--yy-primary)] dark:text-[var(--yy-primary)]" />
              <h3 class="font-bold text-sm">{{ detail.title }}</h3>
            </div>
            <div v-if="detail.paragraphs.length" class="space-y-2.5 text-sm leading-relaxed text-[var(--yy-text)] dark:text-[var(--yy-text)]">
              <p v-for="(para, idx) in detail.paragraphs" :key="idx" class="break-words">
                {{ para }}
              </p>
            </div>
            <p v-else class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              该模块主要为图片/音频展示，当前仅提取纯文本；如需查看图文原页请访问校方公开站点。
            </p>
          </article>
        </div>

        <div class="px-5 pt-3 sheet-safe-bottom sm:pb-4 border-t border-[var(--yy-border)] dark:border-[var(--yy-border)] flex items-center justify-between gap-3 shrink-0">
          <button type="button" class="chip" :disabled="loadingIndex" @click="loadIndex">
            {{ loadingIndex ? '刷新中…' : '刷新目录' }}
          </button>
          <button type="button" class="chip" @click="close">关闭</button>
        </div>
      </div>
    </div>
      </Transition>
  </Teleport>
</template>
