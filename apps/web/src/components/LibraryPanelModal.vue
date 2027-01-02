<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { LibraryOverview, LibrarySearchResult } from '../types'
import { api } from '../api/client'
import AppIcon from './AppIcon.vue'

const props = defineProps<{
  open: boolean
}>()

const emit = defineEmits<{
  (e: 'close'): void
  (e: 'openApp', appId: string): void
}>()

type LibraryTab = 'hot' | 'search' | 'new'

const dialogEl = ref<HTMLElement | null>(null)
const activeTab = ref<LibraryTab>('hot')
const overview = ref<LibraryOverview | null>(null)
const loadingOverview = ref(false)
const overviewError = ref('')

const searchQuery = ref('')
const searchResult = ref<LibrarySearchResult | null>(null)
const searching = ref(false)
const searchError = ref('')
const hasSearched = ref(false)

let lastTriggerEl: HTMLElement | null = null
let overviewSeq = 0
let searchSeq = 0

const FOCUSABLE_SELECTOR = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]',
].join(',')

const sourceLabel = computed(() => {
  const src = activeTab.value === 'search' ? searchResult.value?.source : overview.value?.source
  if (!src) return ''
  return src === 'mock' ? '离线演示数据' : '图书馆公开接口 · 免登'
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

function openMyBorrow() {
  emit('openApp', 'builtin:library-borrow')
  emit('close')
}

async function loadOverview() {
  const seq = ++overviewSeq
  loadingOverview.value = true
  overviewError.value = ''
  try {
    const data = await api.fetchLibraryOverview()
    if (seq === overviewSeq) {
      overview.value = data
    }
  } catch (err) {
    if (seq === overviewSeq) {
      overviewError.value = formatErr(err)
    }
  } finally {
    if (seq === overviewSeq) {
      loadingOverview.value = false
    }
  }
}

async function runSearch(keywordInput?: string) {
  const kw = (keywordInput ?? searchQuery.value).trim()
  if (keywordInput !== undefined) searchQuery.value = kw
  if (!kw) {
    searchError.value = '请输入书名关键词。'
    return
  }
  activeTab.value = 'search'
  hasSearched.value = true
  const seq = ++searchSeq
  searching.value = true
  searchError.value = ''
  try {
    const data = await api.searchLibraryCatalog(kw, 1, 20)
    if (seq === searchSeq) {
      searchResult.value = data
    }
  } catch (err) {
    if (seq === searchSeq) {
      searchError.value = formatErr(err)
    }
  } finally {
    if (seq === searchSeq) {
      searching.value = false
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
      loadOverview()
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
        aria-labelledby="library-panel-title"
        tabindex="-1"
        class="relative glass-panel w-full sm:max-w-2xl max-h-[88vh] flex flex-col rounded-t-[28px] sm:rounded-3xl shadow-2xl focus:outline-none text-[var(--yy-text)] dark:text-[var(--yy-text)]"
      >
        <div class="sm:hidden mx-auto mt-2.5 h-1 w-10 rounded-full bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-primary-soft)] shrink-0" aria-hidden="true" />

        <!-- Header -->
        <div class="px-5 pt-3.5 sm:pt-5 pb-3 border-b border-[var(--yy-border)] dark:border-[var(--yy-border)] flex items-start justify-between gap-3 shrink-0">
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-2">
              <h2 id="library-panel-title" class="text-lg font-bold leading-snug">图书馆排行与检索</h2>
              <span v-if="sourceLabel" class="miku-chamfer px-2 py-0.5 text-[10px] font-semibold miku-badge-teal">
                {{ sourceLabel }}
              </span>
            </div>
            <p class="mt-1 text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              免登查看近 7 天借阅排行、新书通报与馆藏检索（不携带校内 Cookie）。
            </p>
          </div>
          <button
            type="button"
            @click="close"
            class="w-9 h-9 rounded-full bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-surface-alt)] hover:bg-[var(--yy-primary-soft)] dark:hover:bg-[var(--yy-surface-alt)] text-[var(--yy-text)] dark:text-[var(--yy-text)] flex items-center justify-center cursor-pointer shrink-0 transition-colors"
            aria-label="关闭图书馆面板"
          >
            ✕
          </button>
        </div>

        <!-- Tabs -->
        <div class="px-5 pt-3 shrink-0">
          <div class="seg" role="tablist" aria-label="图书馆功能">
            <button
              type="button"
              role="tab"
              :aria-selected="activeTab === 'hot'"
              class="seg-item"
              @click="activeTab = 'hot'"
            >
              借阅排行
            </button>
            <button
              type="button"
              role="tab"
              :aria-selected="activeTab === 'search'"
              class="seg-item"
              @click="activeTab = 'search'"
            >
              馆藏检索
            </button>
            <button
              type="button"
              role="tab"
              :aria-selected="activeTab === 'new'"
              class="seg-item"
              @click="activeTab = 'new'"
            >
              新书通报
            </button>
          </div>
        </div>

        <!-- Body -->
        <div class="px-5 py-4 space-y-3 overflow-y-auto flex-1 min-h-0">
          <!-- Hot Loans Tab -->
          <template v-if="activeTab === 'hot'">
            <div v-if="loadingOverview" class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              正在获取借阅排行…
            </div>
            <div v-else-if="overviewError" role="alert" class="glass-tile rounded-2xl p-4 space-y-2 border-l-[3px] border-l-[var(--yy-border)]">
              <p class="text-xs text-[var(--yy-danger)] dark:text-[var(--yy-danger)] leading-relaxed">加载借阅排行失败：{{ overviewError }}</p>
              <button type="button" class="chip" @click="loadOverview">重试</button>
            </div>
            <template v-else-if="overview?.hotLoans.length">
              <div class="flex items-center justify-between text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] px-1">
                <span>近 7 天热门借阅 Top {{ overview.hotLoans.length }}</span>
                <span class="tabular-nums">共 {{ overview.totalHotLoans }} 条记录</span>
              </div>
              <ol class="space-y-2">
                <li
                  v-for="(book, idx) in overview.hotLoans"
                  :key="book.recordId || book.isbn || idx"
                  class="glass-tile rounded-2xl p-3 flex items-start gap-3"
                >
                  <span
                    class="w-7 h-7 rounded-xl flex items-center justify-center text-xs font-extrabold shrink-0 tabular-nums"
                    :class="idx < 3 ? 'miku-badge-pink' : 'miku-badge-teal'"
                  >
                    {{ idx + 1 }}
                  </span>
                  <div class="min-w-0 flex-1 space-y-1">
                    <div class="font-semibold text-sm leading-snug break-words">{{ book.title }}</div>
                    <div class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] break-words">
                      <span v-if="book.author">{{ book.author }}</span>
                      <span v-if="book.publisher"> · {{ book.publisher }}</span>
                      <span v-if="book.pubDate">（{{ book.pubDate }}）</span>
                    </div>
                    <div class="flex flex-wrap items-center gap-2 text-[11px] tabular-nums">
                      <span v-if="book.callNo" class="px-1.5 py-0.5 rounded-md bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)] text-[var(--yy-text)] dark:text-[var(--yy-text)]">
                        索书号 {{ book.callNo }}
                      </span>
                      <span class="text-[var(--yy-primary)] dark:text-[var(--yy-primary)] font-semibold">
                        可借 {{ book.canLoanCount }} / 馆藏 {{ book.itemCount }}
                      </span>
                      <span class="text-[var(--yy-danger)] dark:text-[var(--yy-danger)] font-semibold">
                        借阅 {{ book.loanCount }} 次
                      </span>
                    </div>
                  </div>
                </li>
              </ol>
            </template>
            <div v-else class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              暂无借阅排行数据。
            </div>
          </template>

          <!-- Search Tab -->
          <template v-else-if="activeTab === 'search'">
            <form class="flex gap-2" @submit.prevent="runSearch()">
              <input
                v-model="searchQuery"
                type="search"
                maxlength="120"
                aria-label="馆藏书名关键词"
                placeholder="输入书名关键词，例如：算法、高等数学"
                class="glass-input flex-1 min-w-0 rounded-2xl px-4 py-2 text-sm"
              />
              <button
                type="submit"
                :disabled="searching"
                class="miku-btn-primary rounded-2xl px-4 py-2 text-xs font-semibold shrink-0 cursor-pointer disabled:opacity-60"
              >
                {{ searching ? '检索中…' : '检索' }}
              </button>
            </form>

            <div v-if="overview?.hotKeywords.length" class="space-y-1.5">
              <div class="text-[11px] font-semibold text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">热门检索词</div>
              <div class="flex flex-wrap gap-1.5">
                <button
                  v-for="kw in overview.hotKeywords"
                  :key="kw.keyword"
                  type="button"
                  class="chip"
                  @click="runSearch(kw.keyword)"
                >
                  {{ kw.keyword }}
                </button>
              </div>
            </div>

            <div v-if="searching" class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              正在检索馆藏目录…
            </div>
            <div v-else-if="searchError" role="alert" class="glass-tile rounded-2xl p-4 space-y-2 border-l-[3px] border-l-[var(--yy-border)]">
              <p class="text-xs text-[var(--yy-danger)] dark:text-[var(--yy-danger)] leading-relaxed">{{ searchError }}</p>
              <button v-if="searchQuery.trim()" type="button" class="chip" @click="runSearch()">重试</button>
            </div>
            <template v-else-if="searchResult?.items.length">
              <div class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] px-1 tabular-nums">
                匹配到 {{ searchResult.total }} 条记录，显示前 {{ searchResult.items.length }} 条
              </div>
              <ul class="space-y-2">
                <li
                  v-for="book in searchResult.items"
                  :key="book.recordId || book.isbn || book.title"
                  class="glass-tile rounded-2xl p-3 space-y-1"
                >
                  <div class="font-semibold text-sm leading-snug break-words">{{ book.title }}</div>
                  <div class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] break-words">
                    <span v-if="book.author">{{ book.author }}</span>
                    <span v-if="book.publisher"> · {{ book.publisher }}</span>
                    <span v-if="book.publishYear"> · {{ book.publishYear }}</span>
                  </div>
                  <div class="flex flex-wrap items-center gap-2 text-[11px] tabular-nums">
                    <span v-if="book.docName" class="miku-chamfer px-2 py-0.5 miku-badge-teal font-semibold">{{ book.docName }}</span>
                    <span v-if="book.callNo" class="px-1.5 py-0.5 rounded-md bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)]">索书号 {{ book.callNo }}</span>
                    <span class="text-[var(--yy-primary)] dark:text-[var(--yy-primary)] font-semibold">
                      在架 {{ book.onShelfCount }} / 复本 {{ book.physicalCount }}
                    </span>
                  </div>
                </li>
              </ul>
            </template>
            <div v-else-if="hasSearched" class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              未找到匹配书目，可尝试缩短关键词。
            </div>
            <div v-else class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              输入关键词或点击上方热门检索词即可查询馆藏。
            </div>
          </template>

          <!-- New Books Tab -->
          <template v-else>
            <div v-if="loadingOverview" class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              正在获取新书通报…
            </div>
            <div v-else-if="overviewError" role="alert" class="glass-tile rounded-2xl p-4 space-y-2 border-l-[3px] border-l-[var(--yy-border)]">
              <p class="text-xs text-[var(--yy-danger)] dark:text-[var(--yy-danger)] leading-relaxed">加载新书通报失败：{{ overviewError }}</p>
              <button type="button" class="chip" @click="loadOverview">重试</button>
            </div>
            <ul v-else-if="overview?.newBooks.length" class="space-y-2">
              <li
                v-for="book in overview.newBooks"
                :key="book.recordId || book.isbn || book.title"
                class="glass-tile rounded-2xl p-3 space-y-1"
              >
                <div class="flex items-start justify-between gap-2">
                  <div class="font-semibold text-sm leading-snug break-words min-w-0 flex-1">{{ book.title }}</div>
                  <span v-if="book.inDate" class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] shrink-0 tabular-nums">
                    {{ book.inDate }}
                  </span>
                </div>
                <div class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] break-words">
                  <span v-if="book.author">{{ book.author }}</span>
                  <span v-if="book.publisher"> · {{ book.publisher }}</span>
                  <span v-if="book.publishYear"> · {{ book.publishYear }}</span>
                </div>
                <div class="flex flex-wrap items-center gap-2 text-[11px] tabular-nums">
                  <span v-if="book.callNo" class="px-1.5 py-0.5 rounded-md bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)]">索书号 {{ book.callNo }}</span>
                  <span class="text-[var(--yy-primary)] dark:text-[var(--yy-primary)] font-semibold">
                    在架 {{ book.onShelfCount }} / 复本 {{ book.physicalCount }}
                  </span>
                </div>
              </li>
            </ul>
            <div v-else class="glass-tile rounded-2xl p-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              暂无新书通报数据。
            </div>
          </template>
        </div>

        <!-- Footer -->
        <div class="px-5 pt-3 sheet-safe-bottom sm:pb-4 border-t border-[var(--yy-border)] dark:border-[var(--yy-border)] flex flex-wrap items-center justify-between gap-2 shrink-0">
          <span class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
            「我的借阅」个人中心含当前借阅、借阅历史与借阅统计图表（无独立借阅报告页）。
          </span>
          <button
            type="button"
            class="chip"
            @click="loadOverview"
            :disabled="loadingOverview"
          >
            {{ loadingOverview ? '刷新中…' : '刷新排行与新书' }}
          </button>
          <button
            type="button"
            class="miku-btn-primary rounded-full px-4 py-2 text-xs font-semibold inline-flex items-center gap-1.5 cursor-pointer"
            @click="openMyBorrow"
          >
            <AppIcon name="library" class-name="w-4 h-4 shrink-0" />
            <span>前往我的借阅</span>
          </button>
        </div>
      </div>
    </div>
      </Transition>
  </Teleport>
</template>
