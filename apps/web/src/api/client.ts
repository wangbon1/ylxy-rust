import { invoke } from '@tauri-apps/api/core'
import type { JwxtMenuProbeItem } from '../types'
import type {
  AuthStatus,
  BootstrapState,
  CampusDirectoryResult,
  CasChallenge,
  EndpointConfig,
  Exam,
  FreeClassroomQuery,
  FreeClassroomResult,
  GpaScale,
  GpaSummary,
  LibraryOverview,
  LibrarySearchResult,
  LightApp,
  LocalExamInput,
  LocalTodoInput,
  NotificationItem,
  OpenLightAppResult,
  ProviderMode,
  SchoolIntroDetail,
  SchoolIntroOverview,
  Score,
  SyncReport,
  TimetableData,
  TodoItem,
  WidgetPrefs,
  WidgetThemeId,
  YwtbOverview,
} from '../types'
import { isThemeId, type ThemeId } from '../themes'

const WIDGET_THEME_KEY = 'ylxy-widget-theme'
const WIDGET_OPACITY_KEY = 'ylxy-widget-opacity'
const DEFAULT_WIDGET_OPACITY = 90

function normalizeWidgetTheme(raw: unknown): WidgetThemeId {
  if (raw === 'follow_app') return 'follow_app'
  if (typeof raw === 'string' && isThemeId(raw)) return raw
  return 'follow_app'
}

function normalizeWidgetOpacity(raw: unknown): number {
  const num = Number(raw)
  if (!Number.isFinite(num)) return DEFAULT_WIDGET_OPACITY
  return Math.max(25, Math.min(100, Math.round(num)))
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__)
}

export function isAndroidBridgeAvailable(): boolean {
  return typeof window !== 'undefined' && Boolean(window.YlxyAndroid)
}

export function downloadOrShareIcs(filename: string, content: string): void {
  const bridge = typeof window !== 'undefined' ? window.YlxyAndroid : undefined
  if (typeof bridge?.shareIcsFile === 'function') {
    const result = bridge.shareIcsFile(filename, content)
    if (result !== 'ok') throw new Error(result || '无法分享日历')
    return
  }
  const url = URL.createObjectURL(new Blob([content], { type: 'text/calendar;charset=utf-8' }))
  const a = document.createElement('a')
  a.href = url
  a.download = filename
  a.click()
  window.setTimeout(() => URL.revokeObjectURL(url), 1000)
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    throw new Error('当前处于纯浏览器预览模式，请在 Tauri 桌面端或 Android 客户端中运行。')
  }
  return invoke<T>(cmd, args)
}

function launchAndroidLightApp(res: OpenLightAppResult): OpenLightAppResult {
  const bridge = window.YlxyAndroid
  if (res.launchToken && bridge) {
    const status =
      res.launchMode === 'external' && typeof bridge.openExternalByToken === 'function'
        ? bridge.openExternalByToken(res.launchToken)
        : bridge.openLightAppByToken(res.launchToken)
    if (typeof status === 'string' && status.startsWith('error:')) {
      const detail = status.slice('error:'.length).trim()
      throw new Error(detail || '无法启动应用页面')
    }
  }
  return res
}

export const api = {
  probeJwxtCourseMenus: () => call<JwxtMenuProbeItem[]>('probe_jwxt_course_menus'),
  getBootstrapState: () => call<BootstrapState>('get_bootstrap_state'),
  syncAll: () => call<SyncReport>('sync_all'),
  getTimetable: (termId?: string | null) =>
    call<TimetableData>('get_timetable', { termId: termId ?? null }),
  getScores: (termId?: string | null) =>
    call<Score[]>('get_scores', { termId: termId ?? null }),
  markScoresSeen: () => call<void>('mark_scores_seen'),
  calculateGpa: (scale: GpaScale, excludedIds: string[], termId?: string | null) =>
    call<GpaSummary>('calculate_gpa', { scale, excludedIds, termId: termId ?? null }),
  getExams: () => call<Exam[]>('get_exams'),
  saveLocalExam: (input: LocalExamInput) => call<Exam[]>('save_local_exam', {
    exam: { ...input, id: input.id ?? '', termId: 'local' },
  }),
  deleteLocalExam: (id: string) => call<Exam[]>('delete_local_exam', { id }),
  exportExamsIcs: () => call<string>('export_exams_ics'),
  exportTimetableIcs: (termId?: string | null, remindMinutes = 15) =>
    call<string>('export_timetable_ics', { termId: termId ?? null, remindMinutes }),
  getNotifications: () => call<NotificationItem[]>('get_notifications'),
  markNotificationRead: (id: string, isRead: boolean) =>
    call<void>('mark_notification_read', { id, isRead }),
  getTodos: () => call<TodoItem[]>('get_todos'),
  saveLocalTodo: (input: LocalTodoInput) => call<TodoItem[]>('save_local_todo', {
    todo: { ...input, id: input.id ?? '', source: '本地自建', completed: false, targetUrl: '' },
  }),
  deleteLocalTodo: (id: string) => call<TodoItem[]>('delete_local_todo', { id }),
  toggleTodo: (id: string, completed: boolean) =>
    call<void>('toggle_todo', { id, completed }),
  getLightApps: () => call<LightApp[]>('get_light_apps'),
  toggleLightAppPin: (id: string, pinned: boolean) =>
    call<void>('toggle_light_app_pin', { id, pinned }),
  openRegisteredApp: async (appId: string) => {
    const res = await call<OpenLightAppResult>('open_light_app', {
      appId,
      notificationId: null,
    })
    return launchAndroidLightApp(res)
  },
  openRegisteredNotice: async (notificationId: string) => {
    const res = await call<OpenLightAppResult>('open_light_app', {
      appId: null,
      notificationId,
    })
    return launchAndroidLightApp(res)
  },
  fetchCasChallenge: () => call<CasChallenge>('fetch_cas_challenge'),
  loginCas: (studentId: string, password: string, captcha?: string | null) =>
    call<AuthStatus>('login_cas', {
      studentId,
      password,
      captcha: captcha?.trim() || null,
    }),
  completeWebviewAuth: (authToken: string) =>
    call<AuthStatus>('complete_webview_auth', { authToken }),
  logout: () => call<AuthStatus>('logout'),
  setProviderMode: (mode: ProviderMode) =>
    call<AuthStatus>('set_provider_mode', { mode }),
  updateEndpointConfig: (config: EndpointConfig) =>
    call<EndpointConfig>('update_endpoint_config', { config }),
  clearCache: () => call<void>('clear_cache'),
  fetchLibraryOverview: () => call<LibraryOverview>('fetch_library_overview'),
  searchLibraryCatalog: (keyword: string, page?: number, rows?: number) =>
    call<LibrarySearchResult>('search_library_catalog', { keyword, page, rows }),
  queryFreeClassrooms: (query: FreeClassroomQuery) =>
    call<FreeClassroomResult>('query_free_classrooms', { query }),
  fetchCampusDirectory: () => call<CampusDirectoryResult>('fetch_campus_directory'),
  fetchYwtbCatalog: () => call<YwtbOverview>('fetch_ywtb_catalog'),
  fetchSchoolIntro: () => call<SchoolIntroOverview>('fetch_school_intro'),
  fetchSchoolIntroModule: (moduleType: string) =>
    call<SchoolIntroDetail>('fetch_school_intro_module', { moduleType }),
  refreshWidget: (): boolean => {
    try {
      const bridge = window.YlxyAndroid
      if (typeof bridge?.refreshWidget !== 'function') return false
      bridge.refreshWidget()
      return true
    } catch {
      return false
    }
  },
  requestPinWidget: (): { status: 'ok' | 'permission' | 'unsupported' | 'error'; message: string } => {
    const fn = window.YlxyAndroid?.requestPinWidget
    if (typeof fn !== 'function') {
      return { status: 'unsupported', message: '请在 Android 客户端中添加到手机桌面' }
    }
    let status: string
    try {
      status = window.YlxyAndroid!.requestPinWidget!()
    } catch {
      return { status: 'error', message: '调用 Android 小组件接口失败，请重新打开应用或在桌面手动添加' }
    }
    if (status === 'ok') {
      return {
        status: 'ok',
        message: '已请求添加到桌面（部分机型会直接添加而不弹窗，请返回桌面查看；若未出现请检查「桌面快捷方式」权限）',
      }
    }
    if (typeof status === 'string' && status.startsWith('permission:')) {
      const detail = status.slice('permission:'.length).trim()
      return {
        status: 'permission',
        message: detail || '未开启「桌面快捷方式」权限，系统拦截了添加弹窗',
      }
    }
    if (typeof status === 'string' && status.startsWith('unsupported:')) {
      const detail = status.slice('unsupported:'.length).trim()
      return { status: 'unsupported', message: detail || '无法自动添加小组件，请在桌面手动添加' }
    }
    if (typeof status === 'string' && status.startsWith('error:')) {
      const detail = status.slice('error:'.length).trim()
      return { status: 'error', message: detail || '无法自动添加小组件，请在桌面手动添加' }
    }
    return { status: 'error', message: '无法自动添加小组件，请在桌面手动添加' }
  },
  openAppPermissionSettings: (): boolean => {
    const fn = window.YlxyAndroid?.openAppPermissionSettings
    if (typeof fn !== 'function') return false
    try {
      return window.YlxyAndroid!.openAppPermissionSettings!() === 'ok'
    } catch {
      return false
    }
  },
  getWidgetPrefs: (): WidgetPrefs => {
    try {
      const nativeJson = window.YlxyAndroid?.getWidgetPrefsJson?.()
      if (nativeJson) {
        const parsed = JSON.parse(nativeJson) as { theme?: unknown; opacity?: unknown }
        return {
          theme: normalizeWidgetTheme(parsed.theme),
          opacity: normalizeWidgetOpacity(parsed.opacity),
        }
      }
    } catch {
      // Fallback to localStorage below.
    }
    return {
      theme: normalizeWidgetTheme(localStorage.getItem(WIDGET_THEME_KEY)),
      opacity: normalizeWidgetOpacity(localStorage.getItem(WIDGET_OPACITY_KEY)),
    }
  },
  setWidgetPrefs: (prefs: WidgetPrefs): void => {
    const safeTheme = normalizeWidgetTheme(prefs.theme)
    const safeOpacity = normalizeWidgetOpacity(prefs.opacity)
    localStorage.setItem(WIDGET_THEME_KEY, safeTheme)
    localStorage.setItem(WIDGET_OPACITY_KEY, String(safeOpacity))
    window.YlxyAndroid?.setWidgetPrefs?.(safeTheme, safeOpacity)
  },
  syncAppThemeToWidget: (theme: ThemeId | 'system'): void => {
    window.YlxyAndroid?.setAppTheme?.(theme)
  },
  consumePendingOpenTab: (): 'timetable' | 'academic' | 'todos' | null => {
    const raw = window.YlxyAndroid?.consumePendingTab?.()
    if (raw === 'timetable' || raw === 'academic' || raw === 'todos') {
      return raw
    }
    return null
  },
}

export function isCourseActiveInWeek(weeksBitmap: number, week: number): boolean {
  if (week < 1 || week > 30) return false
  return ((weeksBitmap >>> (week - 1)) & 1) === 1
}

export function formatWeeksBitmap(weeksBitmap: number): string {
  const weeks: number[] = []
  for (let w = 1; w <= 30; w++) {
    if (isCourseActiveInWeek(weeksBitmap, w)) weeks.push(w)
  }
  if (weeks.length === 0) return '未排周次'
  if (weeks.length === 1) return `第${weeks[0]}周`
  const allOdd = weeks.every((w) => w % 2 === 1)
  const allEven = weeks.every((w) => w % 2 === 0)
  let stepTwo = true
  for (let i = 1; i < weeks.length; i++) {
    if (weeks[i] - weeks[i - 1] !== 2) {
      stepTwo = false
      break
    }
  }
  if ((allOdd || allEven) && stepTwo) {
    return `${weeks[0]}-${weeks[weeks.length - 1]}周(${allOdd ? '单' : '双'})`
  }
  const parts: string[] = []
  let start = weeks[0]
  let prev = weeks[0]
  for (let i = 1; i < weeks.length; i++) {
    if (weeks[i] === prev + 1) {
      prev = weeks[i]
    } else {
      parts.push(start === prev ? `${start}` : `${start}-${prev}`)
      start = prev = weeks[i]
    }
  }
  parts.push(start === prev ? `${start}` : `${start}-${prev}`)
  return `${parts.join(', ')}周`
}

export function formatKeyBackend(backend: string): string {
  switch (backend) {
    case 'windows_dpapi': return 'Windows DPAPI'
    case 'android_keystore_strongbox': return 'Keystore (StrongBox)'
    case 'android_keystore_tee': return 'Keystore (TEE)'
    case 'android_keystore_software': return 'Keystore (软件)'
    case 'android_keystore_unknown': return 'Android Keystore'
    case 'file_0600': return '本地文件密钥'
    default: return backend || '未知后端'
  }
}

export function formatRelativeTime(tsSeconds: number | null): string {
  if (!tsSeconds) return '从未同步'
  const diff = Math.floor(Date.now() / 1000) - tsSeconds
  if (diff < 15) return '刚刚'
  if (diff < 60) return `${diff} 秒前`
  if (diff < 3600) return `${Math.floor(diff / 60)} 分钟前`
  if (diff < 86400) return `${Math.floor(diff / 3600)} 小时前`
  return new Date(tsSeconds * 1000).toLocaleString('zh-CN', {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  })
}
