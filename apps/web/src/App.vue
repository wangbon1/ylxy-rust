<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { api, formatKeyBackend, isTauriRuntime } from './api/client'
import type { BootstrapState } from './types'
import TimetableView from './views/TimetableView.vue'
import AcademicView from './views/AcademicView.vue'
import PortalView from './views/PortalView.vue'
import LightAppsView from './views/LightAppsView.vue'
import SettingsView from './views/SettingsView.vue'
import MikuIcons from './components/MikuIcons.vue'
import MikuDecor from './components/MikuDecor.vue'
import mikuBgLight from './assets/miku-bg-light.webp'
import mikuBgDark from './assets/miku-bg-dark.webp'

type TabKey = 'timetable' | 'academic' | 'portal' | 'apps' | 'settings'

const tabs: { key: TabKey; label: string }[] = [
  { key: 'timetable', label: '课表' },
  { key: 'academic', label: '成绩' },
  { key: 'portal', label: '通知' },
  { key: 'apps', label: '应用' },
  { key: 'settings', label: '设置' },
]

const activeTab = ref<TabKey>('timetable')
const state = ref<BootstrapState | null>(null)
const loading = ref(true)
const syncing = ref(false)
const toastMsg = ref('')
const toastKind = ref<'info' | 'error'>('info')
const errorBanner = ref('')
const darkMode = ref(false)

let toastTimer: number | undefined
function showToast(msg: string, kind: 'info' | 'error' = 'info') {
  toastMsg.value = msg
  toastKind.value = kind
  window.clearTimeout(toastTimer)
  toastTimer = window.setTimeout(() => {
    toastMsg.value = ''
  }, kind === 'error' ? 4200 : 2800)
}

function dismissToast() {
  window.clearTimeout(toastTimer)
  toastMsg.value = ''
}

function formatErrorMessage(err: unknown): string {
  if (err instanceof Error && err.message) return err.message
  if (typeof err === 'object' && err !== null && 'message' in err) {
    const m = (err as { message?: unknown }).message
    if (typeof m === 'string' && m.trim()) return m
  }
  return String(err)
}

function showError(msg: string) {
  errorBanner.value = msg
}

function applySafeInsets(top: number, bottom: number) {
  const safeTop = Number.isFinite(top) ? Math.max(0, Math.round(top)) : 0
  const safeBottom = Number.isFinite(bottom) ? Math.max(0, Math.round(bottom)) : 0
  document.documentElement.style.setProperty('--safe-top', `${safeTop}px`)
  document.documentElement.style.setProperty('--safe-bottom', `${safeBottom}px`)
}

const moduleLabels: Record<string, string> = {
  timetable: '课表',
  scores: '成绩',
  exams: '考试',
  notifications: '通知',
  todos: '待办',
  light_apps: '轻应用',
}

function toggleDark() {
  darkMode.value = !darkMode.value
  document.documentElement.classList.toggle('dark', darkMode.value)
  localStorage.setItem('ylxy-dark', darkMode.value ? '1' : '0')
}

async function loadBootstrap() {
  loading.value = true
  try {
    if (!isTauriRuntime()) {
      showError('请在 Tauri 应用中运行以启用 SQLite 离线核心')
      return
    }
    const boot = await api.getBootstrapState()
    state.value = boot
    if (boot.timetable.courses.length === 0 && boot.auth.mode === 'mock') {
      await handleSync(true)
    }
  } catch (err) {
    showError((err as Error).message)
  } finally {
    loading.value = false
  }
}

async function handleSync(silent = false) {
  if (syncing.value) return
  syncing.value = true
  errorBanner.value = ''
  try {
    const report = await api.syncAll()
    state.value = await api.getBootstrapState()
    api.refreshWidget()
    const failedModules = (report.moduleStatuses ?? []).filter((m) => m.status === 'error')
    const degradedModules = (report.moduleStatuses ?? []).filter((m) => m.status === 'degraded')
    const notices: string[] = []
    if (failedModules.length > 0) {
      const details = failedModules
        .map((m) => {
          const label = moduleLabels[m.module] ?? m.module
          return m.errorMsg ? `${label}（${m.errorMsg}）` : label
        })
        .join('、')
      notices.push(`部分模块同步失败：${details}`)
    }
    if (degradedModules.length > 0) {
      const details = degradedModules
        .map((m) => {
          const label = moduleLabels[m.module] ?? m.module
          return m.errorMsg ? `${label}（${m.errorMsg}）` : label
        })
        .join('、')
      notices.push(`部分模块已降级：${details}`)
    }
    if (notices.length > 0) {
      showError(`${notices.join('；')}；其他模块已更新`)
    }
    if (!silent) {
      const newTip = report.newScoresCount > 0 ? `，新增 ${report.newScoresCount} 门成绩` : ''
      showToast(`同步完成：${report.coursesCount} 门课${newTip}`)
    }
  } catch (err) {
    const e = err as { code?: string; message?: string }
    showError(e.message ?? String(err))
  } finally {
    syncing.value = false
  }
}

async function handleOpenApp(appId: string) {
  const app = state.value?.lightApps.find((a) => a.id === appId)
  const fallbackName = app?.title || '该服务'
  try {
    const res = await api.openRegisteredApp(appId)
    if (res.launchMode === 'external') {
      const label = res.title || fallbackName
      showToast(`已在系统浏览器打开「${label}」（不携带校内 Cookie）`, 'info')
    }
  } catch (err) {
    showToast(`打开「${fallbackName}」失败：${formatErrorMessage(err)}`, 'error')
  }
}

async function handleOpenNotice(notificationId: string) {
  const notice = state.value?.notifications.find((n) => n.id === notificationId)
  const fallbackName = notice?.title || '该通知链接'
  try {
    const res = await api.openRegisteredNotice(notificationId)
    if (res.launchMode === 'external') {
      const label = res.title || fallbackName
      showToast(`已在系统浏览器打开「${label}」（不携带校内 Cookie）`, 'info')
    }
  } catch (err) {
    showToast(`打开通知链接失败：${formatErrorMessage(err)}`, 'error')
  }
}

onMounted(() => {
  if (localStorage.getItem('ylxy-dark') === '1') {
    darkMode.value = true
    document.documentElement.classList.add('dark')
  }
  window.__onYlxySafeInsets = applySafeInsets
  try {
    const rawInsets = window.YlxyAndroid?.getSafeInsetsJson?.()
    if (rawInsets) {
      const parsed = JSON.parse(rawInsets) as { top?: unknown; bottom?: unknown }
      applySafeInsets(Number(parsed.top ?? 0), Number(parsed.bottom ?? 0))
    }
  } catch {
    // Ignore malformed native inset JSON and keep CSS env() fallback.
  }
  window.__onYlxyAuthToken = async (authToken: string) => {
    try {
      const auth = await api.completeWebviewAuth(authToken)
      if (state.value) state.value.auth = auth
      if (auth.loggedIn) {
        errorBanner.value = ''
        showToast('已验证并接管校园会话')
        await handleSync(true)
      } else {
        showError('认证令牌已提交，但未能通过门户会话校验')
      }
    } catch (err) {
      showError((err as Error).message)
    }
  }
  loadBootstrap()
})
</script>

<template>
  <div class="relative min-h-screen flex flex-col md:flex-row text-[#11252C] dark:text-[#EAFBF9]">
    <!-- Fullscreen local Miku anime wallpaper canvas -->
    <div class="miku-canvas" aria-hidden="true">
      <img
        :src="mikuBgLight"
        alt=""
        class="miku-canvas-img"
        :class="darkMode ? 'opacity-0!' : 'opacity-95'"
      />
      <img
        :src="mikuBgDark"
        alt=""
        class="miku-canvas-img"
        :class="darkMode ? 'opacity-92' : 'opacity-0!'"
      />
      <div class="miku-canvas-veil" />
    </div>

    <!-- Desktop Floating Acrylic Sidebar -->
    <aside
      class="hidden md:flex md:w-62 md:flex-col z-20 glass-chrome md:m-3 md:rounded-3xl p-4 shrink-0 sticky top-3 h-[calc(100vh-1.5rem)] overflow-hidden"
    >
      <!-- Subtle bottom-right stage corner motif -->
      <MikuDecor
        variant="stage-corner"
        :tone="darkMode ? 'dark' : 'light'"
        class-name="absolute right-0 bottom-0 w-44 h-24 opacity-35"
      />

      <div class="relative z-10 flex items-center gap-3 px-1.5 mb-5">
        <div
          class="relative w-10 h-10 rounded-2xl miku-btn-primary flex items-center justify-center shrink-0"
        >
          <MikuIcons name="brand" class-name="w-6 h-6 text-white" />
          <span
            class="miku-chamfer absolute -bottom-1 -right-1.5 px-1.5 py-0.5 bg-[#BE185D] text-[8px] leading-none font-bold text-white shadow-xs tabular-nums"
          >
            01
          </span>
        </div>
        <div class="min-w-0">
          <div class="font-bold text-sm leading-tight truncate text-[#11252C] dark:text-[#EAFBF9]">
            智慧榆苑轻享
          </div>
          <div class="mt-1 flex items-center gap-1.5">
            <span
              v-if="state"
              class="miku-chamfer inline-flex items-center px-2 py-0.5 text-[10px] font-semibold"
              :class="state.auth.mode === 'mock' ? 'miku-badge-teal' : 'miku-badge-pink'"
            >
              {{ state.auth.mode === 'mock' ? '离线演示' : '校园实网' }}
            </span>
          </div>
        </div>
      </div>

      <div class="relative z-10 h-px mb-4 bg-gradient-to-r from-[#39C5BB]/40 via-[#39C5BB]/14 to-transparent dark:from-[#7AF2E8]/35 dark:via-[#7AF2E8]/12" />

      <nav class="relative z-10 space-y-1.5 flex-1" aria-label="主导航">
        <button
          v-for="t in tabs"
          :key="t.key"
          type="button"
          @click="activeTab = t.key"
          :aria-current="activeTab === t.key ? 'page' : undefined"
          class="w-full flex items-center justify-between px-3.5 py-2.5 rounded-2xl text-sm font-medium transition cursor-pointer"
          :class="
            activeTab === t.key
              ? 'miku-nav-active font-semibold'
              : 'text-[#3B5B64] dark:text-[#9CC7CC] border border-transparent hover:bg-white/60 dark:hover:bg-white/8 hover:text-[#11252C] dark:hover:text-[#EAFBF9]'
          "
        >
          <span class="flex items-center gap-3">
            <MikuIcons :name="t.key" class-name="w-4.5 h-4.5 shrink-0" />
            <span>{{ t.label }}</span>
          </span>
          <span v-if="activeTab === t.key" class="flex items-center gap-1.5">
            <MikuDecor
              variant="mini-eq"
              :tone="darkMode ? 'dark' : 'light'"
              class-name="w-3.5 h-3"
            />
            <span
              class="w-1.5 h-1.5 rounded-full bg-[#E12885] shadow-[0_0_8px_rgba(225,40,133,0.75)]"
            />
          </span>
        </button>
      </nav>

      <div class="relative z-10 pt-3 mt-3 border-t border-[#39C5BB]/22 dark:border-[#7AF2E8]/18 space-y-2.5">
        <button
          type="button"
          @click="toggleDark"
          class="w-full glass-tile rounded-2xl px-3 py-2 flex items-center justify-between text-xs font-medium text-[#11252C] dark:text-[#EAFBF9] cursor-pointer"
        >
          <span class="flex items-center gap-2">
            <MikuIcons
              :name="darkMode ? 'moon' : 'sun'"
              class-name="w-4 h-4 text-[#0A6363] dark:text-[#7AF2E8]"
            />
            <span>{{ darkMode ? '星夜舞台' : '初音晴空' }}</span>
          </span>
          <span class="miku-chamfer px-2 py-0.5 text-[10px] font-semibold miku-badge-teal">
            切换
          </span>
        </button>
        <div class="flex items-center justify-between px-1.5 text-[11px] text-[#3B5B64] dark:text-[#9CC7CC]">
          <span>离线优先</span>
          <span class="inline-flex items-center gap-1">
            <MikuIcons name="shield" class-name="w-3.5 h-3.5 text-[#0A6363] dark:text-[#7AF2E8]" />
            <span>{{ state ? formatKeyBackend(state.auth.keyBackend) : '密钥保护' }}</span>
          </span>
        </div>
      </div>
    </aside>

    <!-- Main Area -->
    <div class="relative z-10 flex-1 flex flex-col min-w-0">
      <!-- Mobile Frosted Topbar -->
      <header class="md:hidden mobile-header-chrome safe-top sticky top-0 z-30 px-3 pb-1.5">
        <div class="pt-2">
          <div class="glass-chrome rounded-2xl px-3.5 py-2.5 flex items-center justify-between gap-2">
            <div class="flex items-center gap-2.5 min-w-0">
              <div class="relative w-8 h-8 rounded-xl miku-btn-primary flex items-center justify-center shrink-0">
                <MikuIcons name="brand" class-name="w-5 h-5 text-white" />
                <span class="miku-chamfer absolute -bottom-0.5 -right-1 px-1 py-0.5 bg-[#BE185D] text-[7px] leading-none font-bold text-white tabular-nums">
                  01
                </span>
              </div>
              <span class="font-bold text-sm truncate">智慧榆苑轻享</span>
            </div>

            <div class="flex items-center gap-2 shrink-0">
              <span
                v-if="state"
                class="miku-chamfer text-[10px] px-2 py-0.5 font-semibold"
                :class="state.auth.mode === 'mock' ? 'miku-badge-teal' : 'miku-badge-pink'"
              >
                {{ state.auth.mode === 'mock' ? '离线演示' : '校园实网' }}
              </span>
              <button
                type="button"
                @click="toggleDark"
                class="w-8 h-8 rounded-xl glass-tile flex items-center justify-center text-[#0A6363] dark:text-[#7AF2E8] cursor-pointer"
                :aria-label="darkMode ? '切换初音晴空浅色主题' : '切换星夜舞台深色主题'"
              >
                <MikuIcons :name="darkMode ? 'sun' : 'moon'" class-name="w-4 h-4" />
              </button>
            </div>
          </div>
        </div>
      </header>

      <main class="flex-1 px-3.5 pt-3.5 mobile-main-pad md:p-6 md:pl-3 md:pb-8 max-w-5xl w-full mx-auto space-y-4">
        <!-- Persistent Dismissible Error Banner -->
        <div
          v-if="errorBanner"
          role="alert"
          class="overflow-hidden rounded-2xl bg-[#FFF0F6]/92 dark:bg-[#3A1426]/86 backdrop-blur-lg border border-[#E12885]/38 px-4 py-3 text-xs text-[#9D174D] dark:text-[#FFB3D6] flex items-start justify-between gap-3 shadow-sm"
        >
          <span class="min-w-0 flex-1 leading-relaxed [overflow-wrap:anywhere]">{{ errorBanner }}</span>
          <div class="flex items-center gap-2 shrink-0">
            <button
              type="button"
              @click="handleSync(false)"
              class="px-2.5 py-1 rounded-full bg-[#B5165B] text-white font-semibold cursor-pointer hover:brightness-110 transition"
            >
              重试
            </button>
            <button
              type="button"
              @click="errorBanner = ''"
              class="w-6 h-6 rounded-full flex items-center justify-center hover:bg-[#E12885]/15 font-bold cursor-pointer"
              aria-label="关闭错误提示"
            >
              ✕
            </button>
          </div>
        </div>

        <div
          v-if="loading && !state"
          class="relative overflow-hidden glass-panel rounded-3xl py-20 text-center text-sm text-[#3B5B64] dark:text-[#9CC7CC] flex flex-col items-center gap-3"
        >
          <MikuDecor
            variant="ribbon-bow"
            :tone="darkMode ? 'dark' : 'light'"
            class-name="w-16 h-9 opacity-60"
          />
          <span>正在读取本地离线缓存...</span>
        </div>

        <template v-else-if="state">
          <TimetableView
            v-if="activeTab === 'timetable'"
            :timetable="state.timetable"
            :last-sync-at="state.auth.lastSyncAt"
            :syncing="syncing"
            :module-statuses="state.moduleStatuses"
            @sync="handleSync(false)"
            @refresh-widget="api.refreshWidget()"
          />
          <AcademicView
            v-else-if="activeTab === 'academic'"
            :scores="state.scores"
            :initial-gpa="state.gpa"
            :exams="state.exams"
            :module-statuses="state.moduleStatuses"
            :auth-mode="state.auth.mode"
            :syncing="syncing"
            @sync="handleSync(false)"
            @toast="showToast"
            @scores-updated="(items) => (state!.scores = items)"
          />
          <PortalView
            v-else-if="activeTab === 'portal'"
            :notifications="state.notifications"
            :todos="state.todos"
            @update-notifications="(items) => (state!.notifications = items)"
            @update-todos="(items) => (state!.todos = items)"
            @open-notice="handleOpenNotice"
          />
          <LightAppsView
            v-else-if="activeTab === 'apps'"
            :apps="state.lightApps"
            :auth-mode="state.auth.mode"
            :syncing="syncing"
            :module-statuses="state.moduleStatuses"
            @update-apps="(apps) => (state!.lightApps = apps)"
            @open-app="handleOpenApp"
            @sync="handleSync(false)"
            @toast="showToast"
          />
          <SettingsView
            v-else-if="activeTab === 'settings'"
            :auth="state.auth"
            :endpoints="state.endpoints"
            :db-path="state.dbPath"
            :widget-updated-at="state.widgetUpdatedAt"
            :dark-mode="darkMode"
            @auth-updated="(a) => (state!.auth = a)"
            @endpoints-updated="(c) => (state!.endpoints = c)"
            @toggle-dark="toggleDark"
            @reload="loadBootstrap"
            @toast="showToast"
            @error="showError"
          />
        </template>
      </main>
    </div>

    <!-- Mobile Floating Capsule Bottom Dock -->
    <nav class="md:hidden mobile-dock-offset fixed inset-x-3 z-30" aria-label="底部导航">
      <div class="glass-chrome rounded-full px-1.5 py-1.5 grid grid-cols-5 gap-0.5">
        <button
          v-for="t in tabs"
          :key="t.key"
          type="button"
          @click="activeTab = t.key"
          :aria-current="activeTab === t.key ? 'page' : undefined"
          class="relative py-1.5 rounded-full flex flex-col items-center justify-center gap-0.5 text-[10px] font-medium transition cursor-pointer"
          :class="
            activeTab === t.key
              ? 'miku-nav-active font-semibold'
              : 'text-[#3B5B64] dark:text-[#9CC7CC]'
          "
        >
          <MikuIcons :name="t.key" class-name="w-4.5 h-4.5" />
          <span>{{ t.label }}</span>
          <span
            v-if="activeTab === t.key"
            class="absolute top-1 right-3.5 w-1.5 h-1.5 rounded-full bg-[#E12885] shadow-[0_0_6px_rgba(225,40,133,0.8)]"
          />
        </button>
      </div>
    </nav>

    <!-- Frosted Toast -->
    <button
      v-if="toastMsg"
      type="button"
      :role="toastKind === 'error' ? 'alert' : 'status'"
      aria-live="polite"
      @click="dismissToast"
      class="fixed mobile-toast-offset md:bottom-6 left-1/2 -translate-x-1/2 z-50 max-w-[calc(100vw-2rem)] sm:max-w-md px-4 py-2.5 rounded-2xl border backdrop-blur-md text-xs font-semibold leading-snug shadow-lg flex items-center gap-2 text-left cursor-pointer transition"
      :class="
        toastKind === 'error'
          ? 'bg-[#9D174D]/96 dark:bg-[#FFB3D6]/96 text-white dark:text-[#3A0C20] border-[#FF99C8]/55'
          : 'bg-[#096263]/95 dark:bg-[#7AF2E8]/94 text-white dark:text-[#07141E] border-white/40'
      "
      aria-label="关闭提示"
    >
      <span
        class="w-2 h-2 rounded-full shrink-0"
        :class="
          toastKind === 'error'
            ? 'bg-[#FFD6E8] dark:bg-[#9D174D]'
            : 'bg-[#FF66B2] dark:bg-[#BE185D]'
        "
      />
      <span class="[overflow-wrap:anywhere]">{{ toastMsg }}</span>
    </button>
  </div>
</template>
