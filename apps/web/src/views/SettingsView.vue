<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { themes, type ThemeId } from '../themes'
import type { AuthStatus, CasChallenge, EndpointConfig, ProviderMode } from '../types'
import { api, formatKeyBackend, formatRelativeTime, isAndroidBridgeAvailable } from '../api/client'
import MikuIcons from '../components/MikuIcons.vue'
import MikuDecor from '../components/MikuDecor.vue'

const props = defineProps<{
  auth: AuthStatus
  endpoints: EndpointConfig
  dbPath: string
  widgetUpdatedAt: number | null
  darkMode: boolean
  theme: ThemeId
}>()

const emit = defineEmits<{
  (e: 'authUpdated', auth: AuthStatus): void
  (e: 'endpointsUpdated', cfg: EndpointConfig): void
  (e: 'toggleDark'): void
  (e: 'setTheme', theme: ThemeId): void
  (e: 'reload'): void
  (e: 'toast', msg: string): void
  (e: 'error', msg: string): void
}>()

const appVersion = __APP_VERSION__
const isAndroid = isAndroidBridgeAvailable()
const studentId = ref(props.auth.studentId ?? '')
const password = ref('')
const captcha = ref('')
const challenge = ref<CasChallenge | null>(null)
const loadingChallenge = ref(false)
const busy = ref(false)

const formEndpoints = reactive<EndpointConfig>({
  portalBase: props.endpoints.portalBase,
  campusBase: props.endpoints.campusBase,
  casLoginUrl: props.endpoints.casLoginUrl,
  webvpnPrefix: props.endpoints.webvpnPrefix,
  allowedHosts: [...props.endpoints.allowedHosts],
})

async function loadChallenge() {
  loadingChallenge.value = true
  try {
    challenge.value = await api.fetchCasChallenge()
    captcha.value = ''
  } catch (err) {
    emit('error', `拉取验证码失败：${(err as Error).message}`)
  } finally {
    loadingChallenge.value = false
  }
}

async function switchMode(mode: ProviderMode) {
  try {
    const prevMode = props.auth.mode
    const auth = await api.setProviderMode(mode)
    if (prevMode !== mode) {
      window.YlxyAndroid?.clearWebViewCookies?.()
    }
    studentId.value = auth.studentId ?? ''
    password.value = ''
    captcha.value = ''
    emit('authUpdated', auth)
    api.refreshWidget()
    emit('reload')
    emit('toast', mode === 'mock' ? '已切换至离线演示模式' : '已切换至校园实网模式')
    if (mode === 'ylu_web' && !isAndroid) {
      await loadChallenge()
    } else {
      challenge.value = null
    }
  } catch (err) {
    emit('error', (err as Error).message)
  }
}

async function handleLogin() {
  busy.value = true
  try {
    const auth = await api.loginCas(studentId.value, password.value, captcha.value)
    emit('authUpdated', auth)
    password.value = ''
    captcha.value = ''
    challenge.value = null
    emit('toast', '统一身份认证成功')
  } catch (err: unknown) {
    const e = err as { code?: string; message?: string }
    emit('error', e.message ?? String(err))
    if (props.auth.mode === 'ylu_web' && !isAndroid) {
      await loadChallenge()
    }
  } finally {
    busy.value = false
  }
}

function openWebAuth() {
  if (window.YlxyAndroid) {
    window.YlxyAndroid.openAuthWebView()
  } else {
    emit('toast', '桌面端请直接点击「获取验证码」使用内置 RSA 表单登录')
  }
}

async function handleLogout() {
  const auth = await api.logout()
  window.YlxyAndroid?.clearWebViewCookies?.()
  challenge.value = null
  emit('authUpdated', auth)
  emit('toast', '已清除本地会话 Cookie')
}

async function saveEndpoints() {
  try {
    const saved = await api.updateEndpointConfig({
      portalBase: formEndpoints.portalBase.trim(),
      campusBase: formEndpoints.campusBase.trim(),
      casLoginUrl: formEndpoints.casLoginUrl.trim(),
      webvpnPrefix: formEndpoints.webvpnPrefix?.trim() || null,
      allowedHosts: formEndpoints.allowedHosts,
    })
    emit('endpointsUpdated', saved)
    emit('toast', '端点配置已校验并保存')
  } catch (err) {
    emit('error', (err as Error).message)
  }
}

async function handleClearCache() {
  await api.clearCache()
  emit('reload')
  emit('toast', '本地缓存已清空')
}

onMounted(() => {
  if (props.auth.mode === 'ylu_web' && !props.auth.loggedIn && !isAndroid) {
    loadChallenge()
  }
})
</script>

<template>
  <div class="space-y-4 max-w-2xl">
    <section class="glass-panel rounded-3xl p-5 space-y-3" aria-label="外观主题">
      <div>
        <h2 class="section-title">外观主题</h2>
        <p class="mt-1 text-xs text-[#3B5B64] dark:text-[#9CC7CC]">选择配色后立即应用，并在本机保存。</p>
      </div>
      <div class="grid grid-cols-2 sm:grid-cols-4 gap-2">
        <button
          v-for="option in themes"
          :key="option.id"
          type="button"
          :aria-pressed="theme === option.id"
          @click="emit('setTheme', option.id)"
          class="theme-option rounded-2xl p-2.5 text-left text-xs font-semibold"
        >
          <span
            class="block h-10 rounded-xl mb-2 border border-white/45"
            :style="{ background: 'linear-gradient(135deg, ' + option.colors[0] + ', ' + option.colors[1] + ')' }"
          />
          <span>{{ option.name }}</span>
          <span v-if="theme === option.id" class="ml-1" aria-hidden="true">✓</span>
        </button>
      </div>
    </section>
    <!-- Account & Mode Card -->
    <div class="relative overflow-hidden glass-panel rounded-3xl p-5 space-y-4">
      <MikuDecor
        variant="stage-corner"
        :tone="darkMode ? 'dark' : 'light'"
        class-name="absolute right-0 bottom-0 w-44 h-24 opacity-25"
      />

      <div class="relative z-10 flex items-center justify-between gap-3">
        <div class="flex items-center gap-3 min-w-0">
          <div class="relative w-11 h-11 rounded-2xl miku-btn-primary flex items-center justify-center shrink-0">
            <MikuIcons name="brand" class-name="w-6 h-6 text-white" />
            <span class="miku-chamfer absolute -bottom-1 -right-1 px-1 py-0.5 bg-[#BE185D] text-[8px] leading-none font-bold text-white tabular-nums">
              01
            </span>
          </div>
          <div class="min-w-0">
            <div class="font-bold text-base">账号与数据源</div>
            <div class="flex flex-wrap items-center gap-1.5 text-xs text-[#3B5B64] dark:text-[#9CC7CC] mt-0.5">
              <template v-if="auth.loggedIn">
                <span class="font-medium text-[#11252C] dark:text-[#EAFBF9] truncate">
                  {{ auth.displayName ?? auth.studentId }}
                </span>
                <span class="miku-chamfer px-2 py-0.5 miku-badge-teal text-[10px] font-semibold tabular-nums">
                  Cookie {{ auth.cookieCount }} 条
                </span>
              </template>
              <span v-else>当前未登录</span>
            </div>
          </div>
        </div>
        <button
          type="button"
          @click="emit('toggleDark')"
          class="glass-tile px-3 py-1.5 rounded-full text-xs font-medium flex items-center gap-1.5 cursor-pointer shrink-0"
        >
          <MikuIcons
            :name="darkMode ? 'sun' : 'moon'"
            class-name="w-3.5 h-3.5 text-[#0A6363] dark:text-[#7AF2E8]"
          />
          <span>{{ darkMode ? '初音晴空' : '星夜舞台' }}</span>
        </button>
      </div>

      <div class="relative z-10 grid grid-cols-2 gap-2">
        <button
          type="button"
          @click="switchMode('mock')"
          class="py-2 rounded-2xl text-xs font-semibold transition cursor-pointer"
          :class="
            auth.mode === 'mock'
              ? 'miku-btn-primary'
              : 'glass-tile text-[#3B5B64] dark:text-[#9CC7CC]'
          "
        >
          离线演示 (Mock)
        </button>
        <button
          type="button"
          @click="switchMode('ylu_web')"
          class="py-2 rounded-2xl text-xs font-semibold transition cursor-pointer"
          :class="
            auth.mode === 'ylu_web'
              ? 'miku-btn-primary'
              : 'glass-tile text-[#3B5B64] dark:text-[#9CC7CC]'
          "
        >
          校园实网 (CAS RSA)
        </button>
      </div>

      <!-- Android YLU Web Mode: primary WebView auth (avoids rustls legacy TLS 1.2 CBC failure) -->
      <div
        v-if="auth.mode === 'ylu_web' && isAndroid"
        class="relative z-10 space-y-3 pt-3 border-t border-[#39C5BB]/22 dark:border-[#7AF2E8]/16"
      >
        <p class="text-xs text-[#3B5B64] dark:text-[#9CC7CC] leading-relaxed">
          Android 端通过系统安全 WebView 完成官方认证与图形验证码，并经单次原生令牌同步门户与正方教务会话（前端脚本不可读取 Cookie）。
        </p>
        <div class="flex flex-wrap gap-2">
          <button
            type="button"
            @click="openWebAuth"
            class="px-5 py-2.5 rounded-full miku-btn-primary text-xs font-semibold cursor-pointer"
          >
            统一身份网页登录（门户 + 教务）
          </button>
          <button
            v-if="auth.loggedIn"
            type="button"
            @click="handleLogout"
            class="px-4 py-2.5 rounded-full miku-badge-pink text-xs font-semibold ml-auto cursor-pointer hover:brightness-95 transition"
          >
            退出登录
          </button>
        </div>

        <div class="rounded-2xl bg-[#FFFBEB]/92 dark:bg-[#3A280A]/76 border border-[#F59E0B]/45 px-3.5 py-2.5 text-[11px] text-[#853D0A] dark:text-[#FDE68A] leading-relaxed">
          注意：当前学校融合门户（newportal.yulinu.edu.cn:4106）仅提供明文 HTTP，统一认证登录走 HTTPS，但门户业务会话与同步流量不具备 TLS 传输加密，请在可信校园网内或配置 HTTPS WebVPN 后使用。
        </div>

        <p class="text-[11px] text-[#3B5B64] dark:text-[#9CC7CC] leading-relaxed pt-1">
          已接入 cas.yulinu.edu.cn（RSA + 验证码）、newportal.yulinu.edu.cn:4106 融合门户（通知、待办、轻应用目录及课表兜底）与正方教务 jwxt.yulinu.edu.cn（整学期课表、成绩与考试查询）。
        </p>
      </div>

      <!-- Desktop / Mock Mode: inline form login -->
      <form v-else @submit.prevent="handleLogin" class="relative z-10 space-y-2.5 pt-3 border-t border-[#39C5BB]/22 dark:border-[#7AF2E8]/16">
        <input
          v-model="studentId"
          type="text"
          placeholder="学号 / 工号（榆林大学统一认证）"
          class="glass-input w-full px-4 py-2.5 rounded-2xl text-sm"
        />
        <input
          v-model="password"
          type="password"
          placeholder="密码（本地 RSA 公钥加密提交，绝不落盘明文）"
          class="glass-input w-full px-4 py-2.5 rounded-2xl text-sm"
        />

        <!-- Live Captcha Row -->
        <div v-if="auth.mode === 'ylu_web'" class="flex items-center gap-2">
          <input
            v-model="captcha"
            type="text"
            maxlength="6"
            placeholder="输入图片验证码"
            class="glass-input flex-1 px-4 py-2.5 rounded-2xl text-sm"
          />
          <button
            type="button"
            @click="loadChallenge"
            class="h-10 min-w-[96px] rounded-2xl border border-[#39C5BB]/38 bg-white/95 overflow-hidden flex items-center justify-center text-[11px] font-medium text-[#3B5B64] cursor-pointer shrink-0 shadow-xs"
            title="点击刷新验证码"
          >
            <img
              v-if="challenge?.captchaDataUrl"
              :src="challenge.captchaDataUrl"
              alt="验证码"
              class="h-full w-auto object-contain"
            />
            <span v-else>{{ loadingChallenge ? '加载中...' : '获取验证码' }}</span>
          </button>
        </div>

        <div class="flex flex-wrap gap-2 pt-1">
          <button
            type="submit"
            :disabled="busy"
            class="px-5 py-2 rounded-full miku-btn-primary text-xs font-semibold cursor-pointer disabled:opacity-60"
          >
            {{ busy ? '登录中...' : 'CAS 登录' }}
          </button>
          <button
            v-if="isAndroidBridgeAvailable()"
            type="button"
            @click="openWebAuth"
            class="glass-tile px-4 py-2 rounded-full text-xs font-semibold cursor-pointer"
          >
            网页认证兜底
          </button>
          <button
            v-if="auth.loggedIn"
            type="button"
            @click="handleLogout"
            class="px-4 py-2 rounded-full miku-badge-pink text-xs font-semibold ml-auto cursor-pointer hover:brightness-95 transition"
          >
            退出登录
          </button>
        </div>

        <div
          v-if="auth.mode === 'ylu_web'"
          class="rounded-2xl bg-[#FFFBEB]/92 dark:bg-[#3A280A]/76 border border-[#F59E0B]/45 px-3.5 py-2.5 text-[11px] text-[#853D0A] dark:text-[#FDE68A] leading-relaxed"
        >
          注意：当前学校融合门户（newportal.yulinu.edu.cn:4106）仅提供明文 HTTP，统一认证登录走 HTTPS，但门户业务会话与同步流量不具备 TLS 传输加密，请在可信校园网内或配置 HTTPS WebVPN 后使用。
        </div>

        <p v-if="auth.mode === 'ylu_web'" class="text-[11px] text-[#3B5B64] dark:text-[#9CC7CC] leading-relaxed pt-1">
          已接入 cas.yulinu.edu.cn（RSA + 验证码）、newportal.yulinu.edu.cn:4106 融合门户（通知、待办、轻应用目录及课表兜底）与正方教务 jwxt.yulinu.edu.cn（整学期课表、成绩与考试查询）。
        </p>
      </form>
    </div>

    <!-- Endpoint Config -->
    <div class="glass-panel rounded-3xl p-5 space-y-3">
      <div class="font-bold text-sm flex items-center gap-2">
        <span class="w-1.5 h-4 rounded-xs -skew-x-12 bg-gradient-to-b from-[#0E7C7B] to-[#39C5BB]" />
        <span>校园端点与 WebVPN 配置</span>
      </div>
      <div class="space-y-2.5 text-xs">
        <label class="block">
          <span class="text-[#3B5B64] dark:text-[#9CC7CC]">统一身份认证（CAS）</span>
          <input v-model="formEndpoints.casLoginUrl" class="glass-input mt-1 w-full px-3.5 py-2 rounded-2xl" />
        </label>
        <label class="block">
          <span class="text-[#3B5B64] dark:text-[#9CC7CC]">融合门户地址</span>
          <input v-model="formEndpoints.portalBase" class="glass-input mt-1 w-full px-3.5 py-2 rounded-2xl" />
        </label>
        <label class="block">
          <span class="text-[#3B5B64] dark:text-[#9CC7CC]">校内服务地址（白名单 HTTP）</span>
          <input v-model="formEndpoints.campusBase" class="glass-input mt-1 w-full px-3.5 py-2 rounded-2xl" />
        </label>
        <label class="block">
          <span class="text-[#3B5B64] dark:text-[#9CC7CC]">WebVPN 前缀（校外可选）</span>
          <input
            v-model="formEndpoints.webvpnPrefix"
            placeholder="留空表示直连"
            class="glass-input mt-1 w-full px-3.5 py-2 rounded-2xl"
          />
        </label>
      </div>
      <button
        type="button"
        @click="saveEndpoints"
        class="px-5 py-2 rounded-full miku-btn-primary text-xs font-semibold cursor-pointer"
      >
        保存端点配置
      </button>
    </div>

    <!-- Diagnostics -->
    <div class="glass-panel rounded-3xl p-5 space-y-2.5 text-xs text-[#3B5B64] dark:text-[#9CC7CC]">
      <div class="font-bold text-sm text-[#11252C] dark:text-[#EAFBF9] flex items-center gap-2">
        <span class="w-1.5 h-4 rounded-xs -skew-x-12 bg-gradient-to-b from-[#E12885] to-[#FF66B2]" />
        <span>安全与本地诊断</span>
      </div>
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span>应用版本</span>
        <span class="miku-chamfer px-2.5 py-0.5 miku-badge-teal font-semibold tabular-nums">
          v{{ appVersion }}
        </span>
      </div>
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span>密钥保护后端</span>
        <span class="miku-chamfer px-2.5 py-0.5 miku-badge-teal font-semibold">
          {{ formatKeyBackend(auth.keyBackend) }} ({{ auth.keyBackend }})
        </span>
      </div>
      <div class="flex flex-col gap-0.5">
        <span>数据库路径</span>
        <span class="break-all text-[11px] text-[#11252C] dark:text-[#EAFBF9] opacity-85">{{ dbPath }}</span>
      </div>
      <div class="flex items-center justify-between gap-2">
        <span>小组件快照更新</span>
        <span class="tabular-nums text-[#11252C] dark:text-[#EAFBF9]">{{ formatRelativeTime(widgetUpdatedAt) }}</span>
      </div>
      <div class="flex items-center justify-between gap-2">
        <span>Android 原生桥</span>
        <span class="text-[#11252C] dark:text-[#EAFBF9]">
          {{ isAndroidBridgeAvailable() ? '已挂载（JNI 令牌模式）' : '桌面端 / 浏览器' }}
        </span>
      </div>
      <div class="pt-2 flex flex-wrap gap-2">
        <button
          type="button"
          @click="handleClearCache"
          class="px-3.5 py-1.5 rounded-full miku-badge-pink font-semibold cursor-pointer hover:brightness-95 transition"
        >
          清空本地缓存
        </button>
        <button
          v-if="isAndroidBridgeAvailable()"
          type="button"
          @click="api.refreshWidget(); emit('toast', '已发送桌面小组件刷新广播')"
          class="px-3.5 py-1.5 rounded-full miku-badge-teal font-semibold cursor-pointer hover:brightness-95 transition"
        >
          刷新桌面小组件
        </button>
      </div>
    </div>
  </div>
</template>
