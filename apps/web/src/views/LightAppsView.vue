<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { LightApp, ModuleSyncStatus, ProviderMode } from '../types'
import { api } from '../api/client'
import MikuIcons from '../components/MikuIcons.vue'
import MikuDecor from '../components/MikuDecor.vue'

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
  (e: 'sync'): void
  (e: 'toast', msg: string, kind?: 'info' | 'error'): void
}>()

const shortcuts = [
  { label: '我的课表', tab: 'timetable', icon: 'timetable' },
  { label: '我的考试与成绩', tab: 'academic', icon: 'academic' },
  { label: '通知与待办', tab: 'portal', icon: 'portal' },
  { label: '待办事项', tab: 'todos', icon: 'portal' },
  { label: '通讯录', tab: 'contacts', icon: 'contacts' },
] as const

const publicGuides = [
  { id: 'public-guide:network-repair', title: '网络报修平台', description: '校方网络中心直达入口' },
  { id: 'public-guide:service-hall', title: '网上办事大厅介绍', description: '校方介绍页，包含借阅等服务说明' },
]

const query = ref('')
const category = ref('全部')
const filteredGuides = computed(() => {
  if (props.authMode !== 'ylu_web' || category.value !== '全部') return []
  const q = query.value.trim().toLocaleLowerCase()
  return publicGuides.filter((guide) => !q || (guide.title + guide.description).toLocaleLowerCase().includes(q))
})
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
const requestedServices = [
  '空闲教室', '我的借阅', '今日日程', '问卷调查', '我的课表', '我的考试',
  '后勤报修', '校园接诉即办', '同学寄语', '学院邮箱', '教务系统',
  '学习通', '研究生系统', '借阅排行', '借阅报告', '校园地图',
]
const pendingServices = computed(() => {
  const titles = new Set(props.apps.map((app) => app.title.trim()))
  const q = query.value.trim().toLocaleLowerCase()
  if (category.value !== '全部') return []
  return requestedServices.filter((title) => !titles.has(title) && (!q || title.toLocaleLowerCase().includes(q)))
})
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
  <div class="space-y-5">
    <section class="space-y-3">
      <h3 class="section-title">应用内快捷入口</h3>
      <div class="grid grid-cols-2 sm:grid-cols-4 gap-3">
        <button v-for="item in shortcuts" :key="item.tab" type="button"
          class="glass-tile rounded-2xl p-3 flex items-center gap-2 text-left text-sm font-semibold"
          @click="item.tab === 'todos' ? emit('openTodos') : emit('navigate', item.tab)">
          <MikuIcons :name="item.icon" class-name="w-5 h-5 shrink-0 text-[#0A6363] dark:text-[#7AF2E8]" />
          {{ item.label }}
        </button>
      </div>
    </section>
    <section class="glass-panel rounded-3xl p-4 space-y-3">
      <div class="flex items-center justify-between gap-3">
        <div>
          <h2 class="font-bold text-base">校园服务目录</h2>
          <p class="text-xs text-[#3B5B64] dark:text-[#9CC7CC] mt-0.5">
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
      class="glass-panel rounded-2xl p-3 text-xs border-l-[3px] border-l-[#E12885]">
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
            <span class="w-10 h-10 rounded-2xl bg-[#39C5BB]/15 border border-[#39C5BB]/35 flex items-center justify-center text-[#0A6363] dark:text-[#7AF2E8]">
              <MikuIcons :name="appIconName(app.iconKey)" class-name="w-5 h-5" />
            </span>
            <span class="font-semibold text-sm break-words">{{ app.title }}</span>
          </button>
          <button type="button" :disabled="pendingPins.includes(app.id)" @click="togglePin(app)"
            :aria-label="'取消置顶 ' + app.title"
            class="absolute top-2 right-2 w-8 h-8 text-[#A61458] dark:text-[#FF85C0]">★</button>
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
            <span class="w-10 h-10 rounded-2xl bg-white/70 dark:bg-white/10 border border-white/65 dark:border-[#7AF2E8]/22 flex items-center justify-center text-[#0A6363] dark:text-[#7AF2E8]">
              <MikuIcons :name="appIconName(app.iconKey)" class-name="w-5 h-5" />
            </span>
            <span class="font-semibold text-sm break-words">{{ app.title }}</span>
            <span v-if="app.description && app.description !== app.title" class="text-[11px] text-[#3B5B64] dark:text-[#9CC7CC] line-clamp-2">{{ app.description }}</span>
          </button>
          <button type="button" :disabled="pendingPins.includes(app.id)" @click="togglePin(app)"
            :aria-label="(app.pinned ? '取消置顶 ' : '置顶 ') + app.title"
            class="absolute top-2 right-2 w-8 h-8 text-[#A61458] dark:text-[#FF85C0]">
            {{ app.pinned ? '★' : '☆' }}
          </button>
        </div>
      </div>
    </section>

    <section v-if="filteredGuides.length" class="glass-panel rounded-3xl p-4 space-y-3">
      <h3 class="section-title">校方公开入口</h3>
      <button v-for="guide in filteredGuides" :key="guide.id" type="button"
        class="glass-tile rounded-2xl p-3 w-full text-left flex flex-col gap-1"
        @click="emit('openApp', guide.id)">
        <span class="text-sm font-semibold">{{ guide.title }}</span>
        <span class="text-xs opacity-70">{{ guide.description }} · 系统浏览器</span>
      </button>
    </section>

    <section v-if="pendingServices.length && authMode === 'ylu_web'" class="glass-panel rounded-3xl p-4 space-y-3">
      <h3 class="section-title">待接入服务</h3>
      <p class="text-xs text-[#3B5B64] dark:text-[#9CC7CC]">
        以下名称尚未在当前目录中匹配到，入口待核实。
      </p>
      <ul class="grid grid-cols-2 sm:grid-cols-4 gap-2">
        <li v-for="title in pendingServices" :key="title" class="glass-tile rounded-2xl p-3 flex flex-col gap-1">
          <span class="text-sm font-semibold">{{ title }}</span>
          <span class="text-xs opacity-70">待接入</span>
        </li>
      </ul>
    </section>

    <div v-if="!filteredApps.length && !filteredGuides.length && !(authMode === 'ylu_web' && pendingServices.length)" class="glass-panel rounded-3xl py-12 px-6 text-center text-sm flex flex-col items-center gap-3">
      <MikuDecor variant="ribbon-bow" tone="teal" class-name="w-14 h-8 opacity-55" />
      <p>{{ apps.length ? '没有符合筛选条件的服务' : authMode === 'ylu_web' ? '请登录校园门户后刷新目录' : '暂无校园服务' }}</p>
      <button v-if="apps.length" type="button" class="chip" @click="query = ''; category = '全部'; collapsed = []">清除筛选</button>
    </div>
  </div>
</template>
