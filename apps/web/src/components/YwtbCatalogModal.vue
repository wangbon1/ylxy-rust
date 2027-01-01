<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { YwtbOverview, YwtbServiceItem } from '../types'
import { api } from '../api/client'
import AppIcon from './AppIcon.vue'

const props = defineProps<{
  open: boolean
}>()

const emit = defineEmits<{
  (e: 'close'): void
  (e: 'openApp', appId: string): void
}>()

const dialogEl = ref<HTMLElement | null>(null)
const overview = ref<YwtbOverview | null>(null)
const loading = ref(false)
const errorMsg = ref('')
const query = ref('')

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

const filteredHotServices = computed(() => {
  const list = overview.value?.hotServices ?? []
  const q = query.value.trim().toLocaleLowerCase()
  if (!q) return list
  return list.filter((item) =>
    [item.name, item.department, item.category].some((v) => v.toLocaleLowerCase().includes(q)),
  )
})

const groupedDepartments = computed(() => {
  const list = overview.value?.services ?? []
  const q = query.value.trim().toLocaleLowerCase()
  const map = new Map<string, YwtbServiceItem[]>()
  for (const svc of list) {
    if (q && ![svc.name, svc.department, svc.category].some((v) => v.toLocaleLowerCase().includes(q))) {
      continue
    }
    const dept = svc.department.trim() || '其他部门'
    if (!map.has(dept)) map.set(dept, [])
    map.get(dept)!.push(svc)
  }
  return Array.from(map, ([department, items]) => ({ department, items }))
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

function openYwtb() {
  emit('openApp', 'builtin:ywtb')
  emit('close')
}

async function loadCatalog() {
  const seq = ++reqSeq
  loading.value = true
  errorMsg.value = ''
  try {
    const data = await api.fetchYwtbCatalog()
    if (seq === reqSeq) {
      overview.value = data
    }
  } catch (err) {
    if (seq === reqSeq) {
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
      loadCatalog()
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
        aria-labelledby="ywtb-catalog-title"
        tabindex="-1"
        class="relative glass-panel w-full sm:max-w-2xl max-h-[88vh] flex flex-col rounded-t-[28px] sm:rounded-3xl shadow-2xl focus:outline-none text-[var(--yy-text)] dark:text-[var(--yy-text)]"
      >
        <div class="sm:hidden mx-auto mt-2.5 h-1 w-10 rounded-full bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-primary-soft)] shrink-0" aria-hidden="true" />

        <!-- Header -->
        <div class="px-5 pt-3.5 sm:pt-5 pb-3 border-b border-[var(--yy-border)] dark:border-[var(--yy-border)] flex items-start justify-between gap-3 shrink-0">
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-2">
              <h2 id="ywtb-catalog-title" class="text-lg font-bold leading-snug">一网通办服务目录</h2>
              <span v-if="overview?.source" class="miku-chamfer px-2 py-0.5 text-[10px] font-semibold miku-badge-teal">
                {{ overview.source === 'mock' ? '离线演示数据' : '一网通办公开目录' }}
              </span>
            </div>
            <p class="mt-1 text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              浏览各部门办事事项与热门服务，具体办理请进入一网通办大厅。
            </p>
          </div>
          <button
            type="button"
            @click="close"
            class="w-9 h-9 rounded-full bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-surface-alt)] hover:bg-[var(--yy-primary-soft)] dark:hover:bg-[var(--yy-surface-alt)] text-[var(--yy-text)] dark:text-[var(--yy-text)] flex items-center justify-center cursor-pointer shrink-0 transition-colors"
            aria-label="关闭一网通办目录"
          >
            ✕
          </button>
        </div>

        <!-- Body -->
        <div class="px-5 py-4 space-y-4 overflow-y-auto flex-1 min-h-0">
          <div v-if="loading" class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
            正在加载一网通办目录…
          </div>

          <div v-else-if="errorMsg" role="alert" class="glass-tile rounded-2xl p-4 space-y-2 border-l-[3px] border-l-[var(--yy-border)]">
            <p class="text-xs text-[var(--yy-danger)] dark:text-[var(--yy-danger)] leading-relaxed">加载失败：{{ errorMsg }}</p>
            <button type="button" class="chip" @click="loadCatalog">重试</button>
          </div>

          <template v-else-if="overview">
            <!-- Stats strip -->
            <div class="grid grid-cols-3 gap-2 text-center">
              <div class="glass-tile rounded-2xl py-2.5 px-2">
                <div class="text-base font-extrabold tabular-nums text-[var(--yy-primary)] dark:text-[var(--yy-primary)]">
                  {{ overview.totalHandled }}
                </div>
                <div class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">累计办理</div>
              </div>
              <div class="glass-tile rounded-2xl py-2.5 px-2">
                <div class="text-base font-extrabold tabular-nums text-[var(--yy-danger)] dark:text-[var(--yy-danger)]">
                  {{ overview.todayApply }}
                </div>
                <div class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">今日申请</div>
              </div>
              <div class="glass-tile rounded-2xl py-2.5 px-2">
                <div class="text-base font-extrabold tabular-nums text-[var(--yy-primary)] dark:text-[var(--yy-primary)]">
                  {{ overview.departmentsCount }}
                </div>
                <div class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">覆盖部门</div>
              </div>
            </div>

            <input
              v-model="query"
              type="search"
              aria-label="搜索一网通办事项"
              placeholder="搜索事项名称、部门或分类"
              class="glass-input w-full rounded-2xl px-4 py-2 text-sm"
            />

            <!-- Hot services -->
            <section v-if="filteredHotServices.length" class="space-y-2">
              <h3 class="section-title section-title-pink">热门服务</h3>
              <div class="grid grid-cols-1 sm:grid-cols-2 gap-2">
                <div
                  v-for="item in filteredHotServices"
                  :key="'hot-' + item.id"
                  class="glass-tile rounded-2xl p-3 flex flex-col gap-1"
                >
                  <div class="font-semibold text-sm break-words">{{ item.name }}</div>
                  <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
                    <span v-if="item.department">{{ item.department }}</span>
                    <span v-if="item.category" class="miku-chamfer px-2 py-0.5 miku-badge-pink font-semibold">{{ item.category }}</span>
                  </div>
                </div>
              </div>
            </section>

            <!-- Grouped departments -->
            <section v-if="groupedDepartments.length" class="space-y-3">
              <h3 class="section-title">部门事项列表</h3>
              <div v-for="group in groupedDepartments" :key="group.department" class="space-y-1.5">
                <div class="flex items-center justify-between px-1 text-xs font-bold text-[var(--yy-primary)] dark:text-[var(--yy-primary)]">
                  <span>{{ group.department }}</span>
                  <span class="font-normal text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] tabular-nums">{{ group.items.length }} 项</span>
                </div>
                <ul class="grid grid-cols-1 sm:grid-cols-2 gap-2">
                  <li
                    v-for="svc in group.items"
                    :key="group.department + '-' + svc.id"
                    class="glass-tile rounded-2xl px-3 py-2.5 flex items-center justify-between gap-2"
                  >
                    <span class="text-sm font-medium break-words min-w-0 flex-1">{{ svc.name }}</span>
                    <span v-if="svc.category" class="text-[10px] px-1.5 py-0.5 rounded-md bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] shrink-0">
                      {{ svc.category }}
                    </span>
                  </li>
                </ul>
              </div>
            </section>

            <div v-else-if="!filteredHotServices.length" class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              没有匹配的办事事项。
            </div>
          </template>
        </div>

        <!-- Footer -->
        <div class="px-5 pt-3 sheet-safe-bottom sm:pb-4 border-t border-[var(--yy-border)] dark:border-[var(--yy-border)] flex items-center justify-between gap-3 shrink-0">
          <button type="button" class="chip" @click="loadCatalog" :disabled="loading">
            {{ loading ? '刷新中…' : '刷新目录' }}
          </button>
          <button
            type="button"
            class="miku-btn-primary rounded-full px-4 py-2 text-xs font-semibold inline-flex items-center gap-1.5 cursor-pointer"
            @click="openYwtb"
          >
            <AppIcon name="globe" class-name="w-4 h-4 shrink-0" />
            <span>进入一网通办</span>
          </button>
        </div>
      </div>
    </div>
      </Transition>
  </Teleport>
</template>
