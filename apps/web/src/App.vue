<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref, watch, nextTick } from 'vue'
import { dockTabs, type TabKey } from './navigation'
import { isThemeId, themes, type ThemeId } from './themes'
import { api, isTauriRuntime } from './api/client'
import { findBuiltinServiceTitle } from './servicesCatalog'
import type { BootstrapState } from './types'
import TimetableView from './views/TimetableView.vue'
import AcademicView from './views/AcademicView.vue'
import PortalView from './views/PortalView.vue'
import LightAppsView from './views/LightAppsView.vue'
import SettingsView from './views/SettingsView.vue'
import ContactsView from './views/ContactsView.vue'
import TodayScheduleModal from './components/TodayScheduleModal.vue'
import LibraryPanelModal from './components/LibraryPanelModal.vue'
import FreeClassroomModal from './components/FreeClassroomModal.vue'
import YwtbCatalogModal from './components/YwtbCatalogModal.vue'
import SchoolIntroModal from './components/SchoolIntroModal.vue'
import AppIcon from './components/AppIcon.vue'


const tabs: { key: TabKey; label: string; title: string }[] = [
  { key: 'timetable', label: '课表', title: '课表' },
  { key: 'academic', label: '教务', title: '成绩与考试' },
  { key: 'portal', label: '门户', title: '通知与待办' },
  { key: 'apps', label: '应用', title: '校园应用' },
  { key: 'contacts', label: '通讯录', title: '校园通讯录' },
  { key: 'settings', label: '设置', title: '设置' },
]

const mobileTabs = computed(() => dockTabs.value.map(key => tabs.find(t => t.key === key)!))
const showMore = ref(false)
function navigateTab(key: TabKey) { activeTab.value = key; showMore.value = false; window.scrollTo(0, 0) }
const appVersion = __APP_VERSION__
const activeTab = ref<TabKey>('timetable')
const portalMode = ref<'notices' | 'todos'>('notices')
const showTodaySchedule = ref(false)
const showLibraryPanel = ref(false)
const showFreeClassrooms = ref(false)
const showYwtbCatalog = ref(false)
const showSchoolIntro = ref(false)
const activeTitle = computed(
  () => tabs.find((t) => t.key === activeTab.value)?.title ?? '智慧榆苑轻享',
)
const unreadNotices = computed(
  () => state.value?.notifications.filter((n) => !n.isRead).length ?? 0,
)
const state = ref<BootstrapState | null>(null)
const loading = ref(true)
const syncing = ref(false)
const toastMsg = ref('')
const toastKind = ref<'info' | 'error'>('info')
const errorBanner = ref('')
const errorNeedsReauth = computed(() => {
  const msg = errorBanner.value
  if (!msg) return false
  return ['会话已过期', '重新登录', '网页认证', 'AuthExpired'].some((kw) => msg.includes(kw))
})
const darkMode = ref(false)
const theme = ref<ThemeId>('mint')

let toastTimer: number | undefined
let toastRemaining=5000,toastStarted=0,toastPaused=false
function resumeToast(){window.clearTimeout(toastTimer);if(toastKind.value==='error'||!toastMsg.value)return;toastPaused=false;toastStarted=performance.now();toastTimer=window.setTimeout(()=>{toastMsg.value=''},toastRemaining)}
function pauseToast(){if(toastPaused)return;toastPaused=true;window.clearTimeout(toastTimer);toastRemaining=Math.max(0,toastRemaining-(performance.now()-toastStarted))}
function showToast(msg:string,kind:'info'|'error'='info'){toastMsg.value=msg;toastKind.value=kind;toastRemaining=5000;toastPaused=false;resumeToast()}
function dismissToast(){window.clearTimeout(toastTimer);toastMsg.value=''}
const pageTitle=ref<HTMLElement|null>(null)
const moreDialog=ref<HTMLDialogElement|null>(null)
let moreTrigger:HTMLElement|null=null
watch(showMore,async open=>{await nextTick();const dialog=moreDialog.value;if(!dialog)return;if(open&&!dialog.open){moreTrigger=document.activeElement as HTMLElement;dialog.showModal();dialog.querySelector<HTMLElement>('h2')?.focus()}else if(!open&&dialog.open){dialog.close();moreTrigger?.isConnected&&moreTrigger.focus()}})
watch(activeTab,async()=>{showMore.value=false;await nextTick();pageTitle.value?.focus()})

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

function handleQuickRenew() {
  if (typeof window.YlxyAndroid?.openAuthWebView === 'function') {
    window.YlxyAndroid.openAuthWebView()
  } else {
    activeTab.value = 'settings'
  }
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

const systemDark = window.matchMedia('(prefers-color-scheme: dark)')
function applyTheme(id: ThemeId) {
  const selected = themes.find(item => item.id === id)!
  theme.value = id
  darkMode.value = selected.dark
  document.documentElement.classList.toggle('dark', selected.dark)
  document.documentElement.dataset.theme = id
  api.syncAppThemeToWidget(localStorage.getItem('ylxy-theme-mode')==='system'?'system':id)
}
function setTheme(id: ThemeId) {
  localStorage.setItem('ylxy-theme-mode', id)
  if (id !== 'night') localStorage.setItem('ylxy-light-theme', id)
  applyTheme(id)
}
function followSystem() {
  localStorage.setItem('ylxy-theme-mode', 'system')
  applyTheme(systemDark.matches ? 'night' : 'mint')
}
function systemChanged() {
  if (localStorage.getItem('ylxy-theme-mode') === 'system') applyTheme(systemDark.matches ? 'night' : 'mint')
}
function toggleDark() {
  const previous = localStorage.getItem('ylxy-light-theme')
  setTheme(darkMode.value ? (isThemeId(previous) && previous !== 'night' ? previous : 'mint') : 'night')
}
function restoreTheme() {
  const mode = localStorage.getItem('ylxy-theme-mode')
  if (isThemeId(mode)) applyTheme(mode)
  else {
    const legacy = localStorage.getItem('ylxy-theme')
    if (isThemeId(legacy) && legacy !== 'night') localStorage.setItem('ylxy-light-theme', legacy)
    followSystem()
  }
}
function handleBack() {
  if(showSchoolIntro.value){showSchoolIntro.value=false;return true}
  if(showYwtbCatalog.value){showYwtbCatalog.value=false;return true}
  if(showFreeClassrooms.value){showFreeClassrooms.value=false;return true}
  if(showLibraryPanel.value){showLibraryPanel.value=false;return true}
  if(showTodaySchedule.value){showTodaySchedule.value=false;return true}
  if(document.querySelector('[aria-modal="true"]')&&!showMore.value){document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));return true}
  if (showMore.value) { showMore.value = false; return true }
  if (activeTab.value !== 'timetable') { navigateTab('timetable'); return true }
  return false
}
const backBridge = window as Window & { __ylxyHandleBack?: () => boolean }
async function loadBootstrap() {
  loading.value = true
  try {
    if (!isTauriRuntime()) {
      showError('请在 Tauri 应用中运行以启用 SQLite 离线核心')
      return
    }
    const boot = await api.getBootstrapState()
    state.value = boot
    api.refreshWidget()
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
  const fallbackName = app?.title || findBuiltinServiceTitle(appId) || '该服务'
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

function handleTodayNavigate(target: 'timetable' | 'academic' | 'todos') {
  if (target === 'todos') {
    portalMode.value = 'todos'
    activeTab.value = 'portal'
    return
  }
  activeTab.value = target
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

function refreshVisibleWidget() {
  if (!document.hidden) api.refreshWidget()
}
onBeforeUnmount(() => { window.clearTimeout(toastTimer); document.removeEventListener('visibilitychange', refreshVisibleWidget); systemDark.removeEventListener('change', systemChanged); delete backBridge.__ylxyHandleBack })
onMounted(() => {
  document.addEventListener('visibilitychange', refreshVisibleWidget)
  systemDark.addEventListener('change', systemChanged)
  backBridge.__ylxyHandleBack = handleBack
  restoreTheme()
  window.__onYlxySafeInsets = applySafeInsets
  window.__onYlxyOpenTab = (tab: string) => {
    if (tab === 'timetable' || tab === 'academic' || tab === 'todos') {
      handleTodayNavigate(tab)
    }
  }
  const pendingTab = api.consumePendingOpenTab()
  if (pendingTab) {
    handleTodayNavigate(pendingTab)
  }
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
 <div class="yy-app">
  <aside class="yy-sidebar glass-chrome">
   <div class="yy-brand"><AppIcon name="brand" class-name="w-10 h-10"/><strong>智慧榆苑<span class="yy-brand-sub">轻享</span></strong></div>
   <nav aria-label="主导航"><button v-for="t in tabs" :key="t.key" type="button" @click="navigateTab(t.key)" class="yy-nav-item" :aria-current="activeTab===t.key?'page':undefined"><AppIcon :name="t.key" class-name="w-6 h-6"/><span>{{t.label}}</span><span v-if="t.key==='portal'&&unreadNotices" class="yy-count" :aria-label="`未读 ${unreadNotices} 条`">{{unreadNotices>99?'99+':unreadNotices}}</span></button></nav>
   <footer class="yy-sidebar-foot"><button type="button" class="yy-theme-button" @click="toggleDark"><AppIcon :name="darkMode?'moon':'sun'" class-name="w-5 h-5"/><span>{{darkMode?'校园深色':'校园浅色'}}</span></button><p>离线优先 · v{{appVersion}}</p></footer>
  </aside>
  <div class="yy-main">
   <header class="yy-mobile-top glass-chrome safe-top"><div class="yy-brand"><AppIcon name="brand" class-name="w-8 h-8"/><strong>智慧榆苑</strong></div><span v-if="state" class="miku-badge-teal yy-badge">{{state.auth.mode==='mock'?'离线演示':'校园实网'}}</span><button type="button" class="yy-icon-button" @click="toggleDark" :aria-label="darkMode?'切换校园浅色':'切换校园深色'"><AppIcon :name="darkMode?'moon':'sun'" class-name="w-5 h-5"/></button></header>
   <main class="yy-content mobile-main-pad">
    <header class="yy-page-heading"><div><h1 ref="pageTitle" tabindex="-1">{{activeTitle}}</h1><p v-if="state">{{state.auth.mode==='mock'?'离线演示':'校园数据'}} · {{syncing?'正在同步…':'本地数据优先'}}</p></div></header>
    <div v-if="errorBanner" role="alert" class="yy-alert"><div class="min-w-0 flex-1">{{errorBanner}}<button v-if="errorNeedsReauth" type="button" class="chip" @click="handleQuickRenew">重新认证</button></div><button class="yy-icon-button" type="button" aria-label="关闭错误提示" @click="errorBanner=''"><AppIcon name="close" class-name="w-5 h-5"/></button></div>
    <div v-if="loading&&!state" class="glass-panel yy-loading" role="status"><span>正在读取本地离线缓存…</span><div class="yy-skeleton"/><div class="yy-skeleton short"/></div>
    <div v-else-if="state" :key="activeTab" class="yy-view">

          <TimetableView
            v-if="activeTab === 'timetable'"
            :timetable="state.timetable"
            :last-sync-at="state.auth.lastSyncAt"
            @open-app="handleOpenApp"
            @toast="showToast"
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
            @exams-updated="(items) => (state!.exams = items)"
          />
          <PortalView
            v-else-if="activeTab === 'portal'"
            v-model:mode="portalMode"
            :notifications="state.notifications"
            :todos="state.todos"
            @update-notifications="(items) => (state!.notifications = items)"
            @update-todos="(items) => (state!.todos = items)"
            @open-notice="handleOpenNotice"
            @toast="showToast"
          />
          <LightAppsView
            v-else-if="activeTab === 'apps'"
            :apps="state.lightApps"
            :auth-mode="state.auth.mode"
            :syncing="syncing"
            :module-statuses="state.moduleStatuses"
            @navigate="(tab) => (activeTab = tab)"
            @open-todos="portalMode = 'todos'; activeTab = 'portal'"
            @open-today="showTodaySchedule = true"
            @open-classrooms="showFreeClassrooms = true"
            @open-library="showLibraryPanel = true"
            @open-ywtb="showYwtbCatalog = true"
            @open-school-intro="showSchoolIntro = true"
            @update-apps="(apps) => (state!.lightApps = apps)"
            @open-app="handleOpenApp"
            @sync="handleSync(false)"
            @toast="showToast"
          />
          <ContactsView v-else-if="activeTab === 'contacts'" />
          <SettingsView
            v-else-if="activeTab === 'settings'"
            :auth="state.auth"
            :endpoints="state.endpoints"
            :db-path="state.dbPath"
            :widget-updated-at="state.widgetUpdatedAt"
            :dark-mode="darkMode"
            :theme="theme"
            @auth-updated="(a) => (state!.auth = a)"
            @endpoints-updated="(c) => (state!.endpoints = c)"
            @toggle-dark="toggleDark"
            @set-theme="setTheme"
            @follow-system="followSystem"
            @reload="loadBootstrap"
            @toast="showToast"
            @error="showError"
          />
          <TodayScheduleModal
            :open="showTodaySchedule"
            :timetable="state.timetable"
            :exams="state.exams"
            :todos="state.todos"
            @close="showTodaySchedule = false"
            @navigate="handleTodayNavigate"
          />
          <LibraryPanelModal
            :open="showLibraryPanel"
            @close="showLibraryPanel = false"
            @open-app="handleOpenApp"
          />
          <FreeClassroomModal
            :open="showFreeClassrooms"
            :timetable="state.timetable"
            @close="showFreeClassrooms = false"
          />
          <YwtbCatalogModal
            :open="showYwtbCatalog"
            @close="showYwtbCatalog = false"
            @open-app="handleOpenApp"
          />
          <SchoolIntroModal
            :open="showSchoolIntro"
            @close="showSchoolIntro = false"
          />
    </div>
    <section v-else class="glass-panel yy-empty"><AppIcon name="offline" class-name="w-10 h-10"/><h2>暂时无法读取本地日程</h2><p>请在应用中启用离线核心，或重试读取已有数据。</p><button type="button" class="miku-btn-primary rounded-xl px-4 py-2" @click="loadBootstrap">重新读取</button></section>
   </main>
  </div>
  <nav class="yy-dock glass-chrome" aria-label="底部导航"><button v-for="t in mobileTabs" :key="t.key" class="yy-dock-item" type="button" @click="navigateTab(t.key)" :aria-current="activeTab===t.key?'page':undefined"><AppIcon :name="t.key" class-name="w-5 h-5"/><span>{{t.label}}</span></button><button type="button" class="yy-dock-item" :data-current-group="!dockTabs.includes(activeTab)" :aria-expanded="showMore" aria-label="更多" :aria-describedby="!dockTabs.includes(activeTab)?'yy-more-current':undefined" aria-controls="yy-more" @click="showMore=true"><AppIcon name="more" class-name="w-5 h-5"/><span>更多</span><small id="yy-more-current" v-if="!dockTabs.includes(activeTab)">当前：{{tabs.find(t=>t.key===activeTab)?.label}}</small></button></nav>
  <dialog id="yy-more" ref="moreDialog" class="ui-more glass-chrome" aria-label="更多页面" @cancel.prevent="showMore=false" @click.self="showMore=false"><header><h2 tabindex="-1">更多页面</h2><button type="button" class="yy-icon-button" @click="showMore=false" aria-label="关闭更多"><AppIcon name="close" class-name="w-5 h-5"/></button></header><nav><button v-for="t in tabs" :key="t.key" type="button" class="yy-nav-item" :aria-current="activeTab===t.key?'page':undefined" @click="navigateTab(t.key)"><AppIcon :name="t.key" class-name="w-5 h-5"/><span>{{t.label}}</span></button></nav></dialog>
  <div v-if="toastMsg" class="yy-toast" :class="{'yy-toast-error':toastKind==='error'}" @mouseenter="pauseToast" @mouseleave="resumeToast" @focusin="pauseToast" @focusout="resumeToast"><span :role="toastKind==='error'?'alert':'status'">{{toastMsg}}</span><button class="yy-icon-button" type="button" aria-label="关闭提示" @click="dismissToast"><AppIcon name="close" class-name="w-5 h-5"/></button></div>
 </div>
</template>
