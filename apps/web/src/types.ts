export type ProviderMode = 'mock' | 'ylu_web'
export type GpaScale = 'standard4' | 'pku4' | 'scale5'

export interface EndpointConfig {
  portalBase: string
  campusBase: string
  casLoginUrl: string
  webvpnPrefix: string | null
  allowedHosts: string[]
}

export interface CasChallenge {
  loginUrl: string
  actionUrl: string
  lt: string | null
  execution: string | null
  rsaExpHex: string | null
  rsaModHex: string | null
  hasCaptcha: boolean
  captchaDataUrl: string | null
}

export interface Term {
  termId: string
  label: string
  startDate: string
  totalWeeks: number
  isCurrent: boolean
}

export interface Course {
  id: string
  termId: string
  name: string
  teacher: string
  location: string
  dayOfWeek: number
  startSection: number
  sectionSpan: number
  weeksBitmap: number
  colorIndex: number
  note: string
}

export interface SectionTime {
  section: number
  start: string
  end: string
}

export interface TimetableData {
  term: Term | null
  terms: Term[]
  currentWeek: number
  courses: Course[]
  sectionTimes: SectionTime[]
}

export interface Score {
  id: string
  termId: string
  courseCode: string
  courseName: string
  credit: number
  scoreRaw: string
  scoreNum: number | null
  gpaPoint: number | null
  courseType: string
  isNew: boolean
}

export interface GpaSummary {
  scale: GpaScale
  gpa: number
  weightedAvgScore: number
  totalCredits: number
  passedCredits: number
  courseCount: number
  excludedCount: number
}

export interface Exam {
  id: string
  termId: string
  courseName: string
  examDate: string
  startTime: string
  endTime: string
  location: string
  seatNo: string
  note: string
}

export interface NotificationItem {
  id: string
  source: string
  category: string
  title: string
  summary: string
  url: string
  publishedAt: string
  isRead: boolean
}

export interface TodoItem {
  id: string
  source: string
  title: string
  category: string
  completed: boolean
  dueAt: string | null
  targetUrl: string
}

export interface LightApp {
  id: string
  title: string
  category: string
  url: string
  iconKey: string
  description: string
  pinned: boolean
  sortOrder: number
}

export interface AuthStatus {
  loggedIn: boolean
  studentId: string | null
  displayName: string | null
  mode: ProviderMode
  cookieCount: number
  lastSyncAt: number | null
  keyBackend: string
}

export interface ModuleSyncStatus {
  module: string
  syncedAt: number
  status: string
  errorMsg: string
}

export interface SyncReport {
  syncedAt: number
  mode: ProviderMode
  coursesCount: number
  scoresCount: number
  newScoresCount: number
  examsCount: number
  notificationsCount: number
  todosCount: number
  lightAppsCount: number
  widgetSnapshotUpdated: boolean
  moduleStatuses: ModuleSyncStatus[]
}

export interface OpenLightAppResult {
  launchMode?: 'in_app' | 'external'
  launchToken?: string
  title?: string
  openedByDesktop: boolean
  desktopSessionShared: boolean
}

export interface BootstrapState {
  auth: AuthStatus
  endpoints: EndpointConfig
  timetable: TimetableData
  scores: Score[]
  gpa: GpaSummary
  exams: Exam[]
  notifications: NotificationItem[]
  todos: TodoItem[]
  lightApps: LightApp[]
  widgetSnapshotPath: string | null
  widgetUpdatedAt: number | null
  dbPath: string
  moduleStatuses: ModuleSyncStatus[]
}

export interface YlxyAndroidBridge {
  openLightAppByToken: (launchToken: string) => string | void
  openExternalByToken?: (launchToken: string) => string | void
  clearWebViewCookies?: () => void
  openAuthWebView: () => void
  refreshWidget: () => void
  getSafeInsetsJson?: () => string
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown
    YlxyAndroid?: YlxyAndroidBridge
    __onYlxyAuthToken?: (authToken: string) => void
    __onYlxySafeInsets?: (top: number, bottom: number) => void
  }
}
