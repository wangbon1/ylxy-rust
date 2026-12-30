<script setup lang="ts">
import { computed } from 'vue'
import type { LightApp, ModuleSyncStatus, ProviderMode } from '../types'
import { api, isAndroidBridgeAvailable } from '../api/client'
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
  (e: 'sync'): void
  (e: 'toast', msg: string, kind?: 'info' | 'error'): void
}>()

const pinnedApps = computed(() => props.apps.filter((a) => a.pinned))
const otherApps = computed(() => props.apps.filter((a) => !a.pinned))
const appsStatus = computed(() =>
  props.moduleStatuses?.find((s) => s.module === 'light_apps'),
)

const knownIcons = new Set(['globe', 'book', 'card', 'library', 'wrench', 'calendar', 'mail', 'door'])
function appIconName(iconKey: string): string {
  return knownIcons.has(iconKey) ? iconKey : 'sparkles'
}

async function togglePin(app: LightApp) {
  const next = !app.pinned
  try {
    await api.toggleLightAppPin(app.id, next)
    emit(
      'updateApps',
      props.apps.map((x) => (x.id === app.id ? { ...x, pinned: next } : x)),
    )
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err)
    emit('toast', `更新置顶失败：${msg}`, 'error')
  }
}
</script>

<template>
  <div class="space-y-5">
    <div class="relative overflow-hidden glass-panel rounded-2xl p-3.5 text-xs text-[#11252C] dark:text-[#EAFBF9] leading-relaxed flex items-start gap-2.5 border-l-[3px] border-l-[#39C5BB]">
      <MikuIcons name="shield" class-name="w-4.5 h-4.5 text-[#0A6363] dark:text-[#7AF2E8] shrink-0 mt-0.5" />
      <span class="relative z-10">
        <template v-if="isAndroidBridgeAvailable()">
          Android 端通过一次性原生令牌（JNI）向系统 WebView 注入会话 Cookie，前端脚本无法读取 Cookie，并严格校验校园白名单。
        </template>
        <template v-else>
          桌面端会以独立受控窗口打开校园服务（仅限白名单域名）。当前版本独立窗口暂不自动共享会话，需在窗口内单独登录。
        </template>
      </span>
    </div>

    <div
      v-if="appsStatus?.status === 'error'"
      class="overflow-hidden glass-panel rounded-2xl p-3.5 text-xs text-[#11252C] dark:text-[#EAFBF9] leading-relaxed flex items-start gap-2.5 border-l-[3px] border-l-[#E12885]"
    >
      <MikuIcons name="shield" class-name="w-4 h-4 text-[#A61458] dark:text-[#FF99C8] shrink-0 mt-0.5" />
      <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">
        轻应用目录同步失败（{{ appsStatus.errorMsg || '请检查校园网或认证状态' }}）。
        <template v-if="apps.length > 0">已保留本地既有列表。</template>
        <template v-else>可前往「设置」重新网页认证后重试。</template>
      </span>
    </div>

    <div
      v-if="apps.length === 0"
      class="glass-panel rounded-3xl py-14 px-6 text-center text-xs text-[#3B5B64] dark:text-[#9CC7CC] flex flex-col items-center gap-3"
    >
      <MikuDecor variant="ribbon-bow" tone="teal" class-name="w-14 h-8 opacity-55" />
      <p class="leading-relaxed max-w-xs">
        <template v-if="authMode === 'ylu_web'">
          暂未同步到校园服务应用，请确认已登录校园门户后点击下方按钮重新同步。
        </template>
        <template v-else>
          暂无可用的轻应用，点击下方按钮尝试同步。
        </template>
      </p>
      <button
        type="button"
        :disabled="syncing"
        @click="emit('sync')"
        class="mt-1 px-4 py-1.5 rounded-full miku-btn-primary text-xs font-semibold inline-flex items-center gap-1.5 cursor-pointer disabled:opacity-60 disabled:cursor-not-allowed"
      >
        <MikuIcons name="refresh" class-name="w-3.5 h-3.5" />
        <span>{{ syncing ? '同步中...' : '立即同步' }}</span>
      </button>
    </div>

    <div v-if="pinnedApps.length > 0" class="space-y-3">
      <h3 class="flex items-center gap-2 text-sm font-semibold text-[#11252C] dark:text-[#EAFBF9] px-1">
        <span class="w-1.5 h-4 rounded-xs -skew-x-12 bg-gradient-to-b from-[#E12885] to-[#FF66B2]" />
        <span>置顶常用</span>
        <MikuDecor variant="diamond-sparkle" tone="pink" class-name="w-4 h-4 opacity-75" />
      </h3>
      <div class="grid grid-cols-2 sm:grid-cols-4 gap-3">
        <div
          v-for="app in pinnedApps"
          :key="app.id"
          class="relative glass-tile rounded-3xl border-t-[#39C5BB]/40 dark:border-t-[#7AF2E8]/32"
        >
          <button
            type="button"
            @click="emit('openApp', app.id)"
            class="w-full h-full text-left rounded-3xl p-4 pr-10 flex flex-col gap-3 cursor-pointer active:bg-white/40 dark:active:bg-white/10 transition-colors"
          >
            <div class="w-10 h-10 rounded-2xl bg-gradient-to-br from-[#39C5BB]/22 to-[#E12885]/12 dark:from-[#7AF2E8]/20 dark:to-[#E12885]/18 border border-[#39C5BB]/38 dark:border-[#7AF2E8]/32 flex items-center justify-center text-[#0A6363] dark:text-[#7AF2E8]">
              <MikuIcons :name="appIconName(app.iconKey)" class-name="w-5 h-5" />
            </div>
            <div>
              <div class="font-semibold text-sm leading-snug">{{ app.title }}</div>
              <div v-if="app.description" class="text-[11px] text-[#3B5B64] dark:text-[#9CC7CC] line-clamp-1 mt-0.5">{{ app.description }}</div>
            </div>
          </button>
          <button
            type="button"
            @click="togglePin(app)"
            class="absolute top-3 right-3 text-[#A61458] dark:text-[#FF85C0] text-sm cursor-pointer hover:scale-110 transition"
            title="取消置顶"
            aria-label="取消置顶"
          >
            ★
          </button>
        </div>
      </div>
    </div>

    <div v-if="otherApps.length > 0" class="space-y-3">
      <h3 class="flex items-center gap-2 text-sm font-semibold text-[#11252C] dark:text-[#EAFBF9] px-1">
        <span class="w-1.5 h-4 rounded-xs -skew-x-12 bg-gradient-to-b from-[#0E7C7B] to-[#39C5BB]" />
        <span>全部校园服务</span>
      </h3>
      <div class="grid grid-cols-2 sm:grid-cols-4 gap-3">
        <div
          v-for="app in otherApps"
          :key="app.id"
          class="relative glass-tile rounded-3xl"
        >
          <button
            type="button"
            @click="emit('openApp', app.id)"
            class="w-full h-full text-left rounded-3xl p-4 pr-10 flex flex-col gap-3 cursor-pointer active:bg-white/40 dark:active:bg-white/10 transition-colors"
          >
            <div class="w-10 h-10 rounded-2xl bg-white/70 dark:bg-white/10 border border-white/85 dark:border-[#7AF2E8]/22 flex items-center justify-center text-[#0A6363] dark:text-[#7AF2E8]">
              <MikuIcons :name="appIconName(app.iconKey)" class-name="w-5 h-5" />
            </div>
            <div>
              <div class="font-semibold text-sm leading-snug">{{ app.title }}</div>
              <div v-if="app.description" class="text-[11px] text-[#3B5B64] dark:text-[#9CC7CC] line-clamp-1 mt-0.5">{{ app.description }}</div>
            </div>
          </button>
          <button
            type="button"
            @click="togglePin(app)"
            class="absolute top-3 right-3 text-[#3B5B64]/65 dark:text-[#9CC7CC]/60 hover:text-[#A61458] dark:hover:text-[#FF85C0] text-sm cursor-pointer transition"
            title="置顶"
            aria-label="置顶"
          >
            ☆
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
