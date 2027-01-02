<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { LightApp, ModuleSyncStatus, ProviderMode } from '../types'
import { api } from '../api/client'
import { filterAvailableBuiltinServices, filterPendingServices } from '../servicesCatalog'
import AppIcon from '../components/AppIcon.vue'

const props = defineProps<{
  apps: LightApp[]
  authMode?: ProviderMode
  syncing?: boolean
  moduleStatuses?: ModuleSyncStatus[]
}>()

const emit = defineEmits<{
  (e: 'updateApps', apps: LightApp[]): void
  (e: 'openApp', appId: string): void
  (e: 'navigate', tab: 'timetable' | 'academic' | 'portal' | 'contacts'): void
  (e: 'openTodos'): void
  (e: 'openToday'): void
  (e: 'openClassrooms'): void
  (e: 'openLibrary'): void
  (e: 'openYwtb'): void
  (e: 'openSchoolIntro'): void
  (e: 'sync'): void
  (e: 'toast', msg: string, kind?: 'info' | 'error'): void
}>()

const shortcuts = [
  { label: '今日日程', tab: 'today', icon: 'calendar' },
  { label: '空闲教室', tab: 'classrooms', icon: 'door' },
  { label: '图书馆排行/检索', tab: 'library', icon: 'library' },
  { label: '一网通办目录', tab: 'ywtb', icon: 'globe' },
  { label: '学校简介', tab: 'schoolIntro', icon: 'book' },
  { label: '我的课表', tab: 'timetable', icon: 'timetable' },
  { label: '我的考试与成绩', tab: 'academic', icon: 'academic' },
  { label: '通知与待办', tab: 'portal', icon: 'portal' },
  { label: '待办事项', tab: 'todos', icon: 'portal' },
  { label: '通讯录', tab: 'contacts', icon: 'contacts' },
] as const

type ShortcutTab = (typeof shortcuts)[number]['tab']
function onShortcutClick(tab: ShortcutTab) {
  if (tab === 'today') emit('openToday')
  else if (tab === 'classrooms') emit('openClassrooms')
  else if (tab === 'library') emit('openLibrary')
  else if (tab === 'ywtb') emit('openYwtb')
  else if (tab === 'schoolIntro') emit('openSchoolIntro')
  else if (tab === 'todos') emit('openTodos')
  else emit('navigate', tab)
}

const query = ref('')
const category = ref('全部')
const filteredBuiltinServices = computed(() =>
  filterAvailableBuiltinServices(props.apps, query.value, category.value, props.authMode),
)
const collapsed = ref<string[]>([])
const pendingPins = ref<string[]>([])
const appsStatus = computed(() => props.moduleStatuses?.find((s) => s.module === 'light_apps'))
const lastCatalogSync = computed(() => {
  const timestamp = appsStatus.value?.syncedAt
  if (!timestamp || !Number.isFinite(timestamp)) return ''
  const date = new Date(timestamp * (timestamp < 1e12 ? 1000 : 1))
  return Number.isNaN(date.getTime()) ? '' : date.toLocaleString('zh-CN')
})
const categories = computed(() => Array.from(new Set(props.apps.map((a) => a.category.trim() || '校内服务'))))
const filteredApps = computed(() => {
  const q = query.value.trim().toLocaleLowerCase()
  return [...props.apps]
    .sort((a, b) => a.sortOrder - b.sortOrder)
    .filter((a) => (category.value === '全部' || (a.category.trim() || '校内服务') === category.value)
      && (!q || [a.title, a.category, a.description].some((v) => v.toLocaleLowerCase().includes(q))))
})
const pendingServices = computed(() =>
  filterPendingServices(props.apps, query.value, category.value, props.authMode),
)
const pinnedApps = computed(() => filteredApps.value.filter((a) => a.pinned))
const groups = computed(() => {
  const map = new Map<string, LightApp[]>()
  for (const app of filteredApps.value) {
    const name = app.category.trim() || '校内服务'
    if (!map.has(name)) map.set(name, [])
    map.get(name)!.push(app)
  }
  return Array.from(map, ([name, apps]) => ({ name, apps }))
})

watch(categories, (values) => {
  if (category.value !== '全部' && !values.includes(category.value)) category.value = '全部'
})

function toggleGroup(name: string) {
  collapsed.value = collapsed.value.includes(name)
    ? collapsed.value.filter((v) => v !== name)
    : [...collapsed.value, name]
}

const knownIcons = new Set(['globe', 'book', 'card', 'library', 'wrench', 'calendar', 'mail', 'door'])
function appIconName(iconKey: string): string {
  return knownIcons.has(iconKey) ? iconKey : 'sparkles'
}

async function togglePin(app: LightApp) {
  if (pendingPins.value.includes(app.id)) return
  pendingPins.value.push(app.id)
  const next = !app.pinned
  try {
    await api.toggleLightAppPin(app.id, next)
    emit('updateApps', props.apps.map((x) => x.id === app.id ? { ...x, pinned: next } : x))
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err)
    emit('toast', '更新置顶失败：' + msg, 'error')
  } finally {
    pendingPins.value = pendingPins.value.filter((id) => id !== app.id)
  }
}
</script>

<template>
  <div class="ui-page space-y-5">
    <section class="space-y-3">
      <h3 class="section-title">应用内快捷入口</h3>
      <div class="grid grid-cols-2 sm:grid-cols-3 gap-3">
        <button v-for="item in shortcuts" :key="item.tab" type="button"
          class="glass-tile rounded-2xl p-3 flex items-center gap-2 text-left text-sm font-semibold cursor-pointer"
          @click="onShortcutClick(item.tab)">
          <AppIcon :name="item.icon" class-name="w-5 h-5 shrink-0 text-[var(--yy-primary)] dark:text-[var(--yy-primary)]" />
          {{ item.label }}
        </button>
      </div>
    </section>
    <section class="glass-panel rounded-3xl p-4 space-y-3">
      <div class="flex items-center justify-between gap-3">
        <div>
          <h2 class="font-bold text-base">校园服务目录</h2>
          <p class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] mt-0.5">
            已同步 {{ apps.length }} 项服务
          </p>
        </div>
        <button type="button" @click="emit('sync')" :disabled="syncing"
          class="miku-btn-primary rounded-full px-3 py-2 text-xs font-semibold disabled:opacity-60">
          {{ syncing ? '同步中…' : '刷新目录' }}
        </button>
      </div>
      <input v-model="query" type="search" aria-label="搜索校园服务" placeholder="搜索服务名称、分类或描述"
        class="glass-input w-full px-4 py-2.5 rounded-2xl text-sm" />
      <div v-if="categories.length" class="flex gap-2 overflow-x-auto no-scrollbar pb-1" aria-label="服务分类">
        <button v-for="name in ['全部', ...categories]" :key="name" type="button"
          class="chip" :aria-pressed="category === name" @click="category = name">{{ name }}</button>
      </div>
    </section>

    <div v-if="appsStatus?.status === 'error'" role="status"
      class="glass-panel rounded-2xl p-3 text-xs border-l-[3px] border-l-[var(--yy-border)]">
      目录同步失败，{{ apps.length ? '当前显示本地缓存。' : '请检查登录状态后刷新。' }}
      <span v-if="lastCatalogSync">最近同步记录：{{ lastCatalogSync }}。</span>
      {{ appsStatus.errorMsg || '' }}
    </div>

    <section v-if="pinnedApps.length" class="space-y-3">
      <h3 class="section-title section-title-pink">置顶常用</h3>
      <div class="grid grid-cols-2 sm:grid-cols-4 gap-3">
        <div v-for="app in pinnedApps" :key="app.id" class="relative glass-tile rounded-3xl">
          <button type="button" @click="emit('openApp', app.id)"
            class="w-full h-full text-left rounded-3xl p-4 pr-9 flex flex-col gap-3">
            <span class="w-10 h-10 rounded-2xl bg-[var(--yy-primary-soft)] border border-[var(--yy-border)] flex items-center justify-center text-[var(--yy-primary)] dark:text-[var(--yy-primary)]">
              <AppIcon :name="appIconName(app.iconKey)" class-name="w-5 h-5" />
            </span>
            <span class="font-semibold text-sm break-words">{{ app.title }}</span>
          </button>
          <button type="button" :disabled="pendingPins.includes(app.id)" @click="togglePin(app)"
            :aria-label="'取消置顶 ' + app.title"
            class="absolute top-2 right-2 w-8 h-8 text-[var(--yy-danger)] dark:text-[var(--yy-text)]">★</button>
        </div>
      </div>
    </section>

    <section v-for="group in groups" :key="group.name" class="space-y-3">
      <button type="button" class="section-title w-full text-left"
        :aria-expanded="!collapsed.includes(group.name)" @click="toggleGroup(group.name)">
        <span>{{ group.name }}</span>
        <span class="text-xs font-normal opacity-70">{{ group.apps.length }}</span>
        <span class="ml-auto pr-1" aria-hidden="true">{{ collapsed.includes(group.name) ? '⌄' : '⌃' }}</span>
      </button>
      <div v-if="!collapsed.includes(group.name)" class="grid grid-cols-2 sm:grid-cols-4 gap-3">
        <div v-for="app in group.apps" :key="app.id" class="relative glass-tile rounded-3xl">
          <button type="button" @click="emit('openApp', app.id)"
            class="w-full h-full text-left rounded-3xl p-4 pr-9 flex flex-col gap-3">
            <span class="w-10 h-10 rounded-2xl bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)] border border-[var(--yy-border)] dark:border-[var(--yy-border)] flex items-center justify-center text-[var(--yy-primary)] dark:text-[var(--yy-primary)]">
              <AppIcon :name="appIconName(app.iconKey)" class-name="w-5 h-5" />
            </span>
            <span class="font-semibold text-sm break-words">{{ app.title }}</span>
            <span v-if="app.description && app.description !== app.title" class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] line-clamp-2">{{ app.description }}</span>
          </button>
          <button type="button" :disabled="pendingPins.includes(app.id)" @click="togglePin(app)"
            :aria-label="(app.pinned ? '取消置顶 ' : '置顶 ') + app.title"
            class="absolute top-2 right-2 w-8 h-8 text-[var(--yy-danger)] dark:text-[var(--yy-text)]">
            {{ app.pinned ? '★' : '☆' }}
          </button>
        </div>
      </div>
    </section>

    <section v-if="filteredBuiltinServices.length" class="glass-panel rounded-3xl p-4 space-y-3">
      <div class="flex items-center justify-between gap-2">
        <h3 class="section-title">官方直达与已核验入口</h3>
        <span class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] tabular-nums">{{ filteredBuiltinServices.length }} 项</span>
      </div>
      <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
        <button v-for="svc in filteredBuiltinServices" :key="svc.id" type="button"
          class="glass-tile rounded-2xl p-3 w-full text-left flex items-start gap-3 cursor-pointer"
          @click="emit('openApp', svc.id)">
          <span class="w-9 h-9 rounded-xl bg-[var(--yy-primary-soft)] border border-[var(--yy-border)] flex items-center justify-center shrink-0 text-[var(--yy-primary)] dark:text-[var(--yy-primary)]">
            <AppIcon :name="appIconName(svc.iconKey)" class-name="w-4.5 h-4.5" />
          </span>
          <span class="min-w-0 flex-1 flex flex-col gap-1">
            <span class="flex flex-wrap items-center gap-2">
              <span class="text-sm font-semibold break-words">{{ svc.title }}</span>
              <span
                class="miku-chamfer px-2 py-0.5 text-[10px] font-semibold shrink-0"
                :class="svc.lane === 'in_app' ? 'miku-badge-teal' : 'miku-badge-pink'"
              >
                {{ svc.lane === 'in_app' ? '校内免登' : '系统浏览器' }}
              </span>
            </span>
            <span class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] leading-snug">{{ svc.description }}</span>
          </span>
        </button>
      </div>
    </section>

    <section v-if="pendingServices.length && authMode === 'ylu_web'" class="glass-panel rounded-3xl p-4 space-y-3">
      <h3 class="section-title">待接入服务</h3>
      <p class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
        以下服务尚未完成接口或入口核实，暂不可直接访问。
      </p>
      <ul class="grid grid-cols-2 sm:grid-cols-4 gap-2">
        <li v-for="item in pendingServices" :key="item.title" class="glass-tile rounded-2xl p-3 flex flex-col gap-1">
          <span class="text-sm font-semibold">{{ item.title }}</span>
          <span class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">{{ item.status }}</span>
        </li>
      </ul>
    </section>

    <div v-if="!filteredApps.length && !filteredBuiltinServices.length && !(authMode === 'ylu_web' && pendingServices.length)" class="glass-panel rounded-3xl py-12 px-6 text-center text-sm flex flex-col items-center gap-3">

      <p>{{ apps.length ? '没有符合筛选条件的服务' : authMode === 'ylu_web' ? '请登录校园门户后刷新目录' : '暂无校园服务' }}</p>
      <button v-if="apps.length" type="button" class="chip" @click="query = ''; category = '全部'; collapsed = []">清除筛选</button>
    </div>
  </div>
</template>
