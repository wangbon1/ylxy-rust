import type {
  Course,
  Exam,
  LightApp,
  ProviderMode,
  TimetableData,
  TodoItem,
} from './types'

export type ServiceLaunchLane = 'in_app' | 'external'

export interface BuiltinServiceItem {
  id: string
  title: string
  description: string
  category: string
  lane: ServiceLaunchLane
  iconKey: string
}

export interface PendingServiceItem {
  title: string
  status: string
}

export interface TodayCourseItem {
  course: Course
  startTime: string
  endTime: string
}

export interface TodayScheduleSummary {
  dateStr: string
  weekday: number
  currentWeek: number
  totalWeeks: number
  inTerm: boolean
  hasTermStart: boolean
  courses: TodayCourseItem[]
  todayExams: Exam[]
  upcomingExams: Exam[]
  pendingTodos: TodoItem[]
}

export const VERIFIED_BUILTIN_SERVICES: readonly BuiltinServiceItem[] = [
  {
    id: 'builtin:jwxt',
    title: '教务系统',
    description: '校内免登 · 课表成绩与考试查询',
    category: '教学教务',
    lane: 'in_app',
    iconKey: 'door',
  },
  {
    id: 'builtin:yjsgl',
    title: '研究生系统',
    description: '研究生院应用平台 · CAS 免登入口',
    category: '教学教务',
    lane: 'in_app',
    iconKey: 'book',
  },
  {
    id: 'builtin:ywtb',
    title: '一网通办',
    description: '校内免登 · 榆林大学一网通办办事大厅',
    category: '校园办事',
    lane: 'in_app',
    iconKey: 'globe',
  },
  {
    id: 'builtin:hqbx',
    title: '后勤报修',
    description: '系统浏览器 · 校内 HTTPS 报修平台',
    category: '校园生活',
    lane: 'external',
    iconKey: 'wrench',
  },
  {
    id: 'builtin:library-borrow',
    title: '我的借阅',
    description: '系统浏览器 · 图书馆个人中心（CAS 跳转）',
    category: '图书资源',
    lane: 'external',
    iconKey: 'library',
  },
  {
    id: 'builtin:library-opac',
    title: '图书馆统一检索',
    description: '系统浏览器 · 馆藏书目与新书检索',
    category: '图书资源',
    lane: 'external',
    iconKey: 'library',
  },
  {
    id: 'builtin:xuexitong',
    title: '学习通',
    description: '系统浏览器 · 榆林大学智课平台',
    category: '学习平台',
    lane: 'external',
    iconKey: 'book',
  },
  {
    id: 'builtin:mail',
    title: '学院邮箱',
    description: '系统浏览器 · 网易企业邮（不携带校内 Cookie）',
    category: '办公通讯',
    lane: 'external',
    iconKey: 'mail',
  },
  {
    id: 'public-guide:service-hall',
    title: '网上办事大厅介绍',
    description: '系统浏览器 · 校方说明页，含常用服务指南',
    category: '校方说明',
    lane: 'external',
    iconKey: 'globe',
  },
  {
    id: 'builtin:campus-map',
    title: '校园地图',
    description: '系统浏览器 · 高德地图榆林大学校园位置（公开免登）',
    category: '校园生活',
    lane: 'external',
    iconKey: 'globe',
  },
]

const BUILTIN_SERVICE_TITLE_ALIASES: Readonly<Record<string, string>> = {
  'public-guide:network-repair': '网络报修平台',
}

export const PENDING_CAMPUS_SERVICES: readonly PendingServiceItem[] = [
  { title: '借阅报告', status: '无独立页 · 个人中心含借阅图表' },
  { title: '校园接诉即办', status: '校内App专用' },
  { title: '问卷调查', status: '待核实入口' },
  { title: '同学寄语', status: '待核实入口' },
]

export function findBuiltinServiceTitle(id: string): string | undefined {
  const matched = VERIFIED_BUILTIN_SERVICES.find((item) => item.id === id)
  if (matched) return matched.title
  return BUILTIN_SERVICE_TITLE_ALIASES[id]
}

export function filterAvailableBuiltinServices(
  syncedApps: LightApp[],
  query: string,
  category: string,
  authMode?: ProviderMode,
): BuiltinServiceItem[] {
  if (authMode !== 'ylu_web') return []
  const syncedTitles = new Set(syncedApps.map((app) => app.title.trim()))
  const q = query.trim().toLocaleLowerCase()
  return VERIFIED_BUILTIN_SERVICES.filter((item) => {
    if (syncedTitles.has(item.title.trim())) return false
    if (category !== '全部' && item.category !== category) return false
    if (!q) return true
    return [item.title, item.category, item.description]
      .some((field) => field.toLocaleLowerCase().includes(q))
  })
}

export function filterPendingServices(
  syncedApps: LightApp[],
  query: string,
  category: string,
  authMode?: ProviderMode,
): PendingServiceItem[] {
  if (authMode !== 'ylu_web' || category !== '全部') return []
  const syncedTitles = new Set(syncedApps.map((app) => app.title.trim()))
  const q = query.trim().toLocaleLowerCase()
  return PENDING_CAMPUS_SERVICES.filter((item) => {
    if (syncedTitles.has(item.title.trim())) return false
    if (!q) return true
    return [item.title, item.status].some((field) => field.toLocaleLowerCase().includes(q))
  })
}

const ISO_DATE_RE = /^(\d{4})-(\d{2})-(\d{2})$/

function parseIsoDateParts(value: string | undefined | null): [number, number, number] | null {
  if (!value) return null
  const match = ISO_DATE_RE.exec(value.trim())
  if (!match) return null
  const year = Number(match[1])
  const month = Number(match[2])
  const day = Number(match[3])
  const check = new Date(year, month - 1, day)
  if (
    check.getFullYear() !== year
    || check.getMonth() !== month - 1
    || check.getDate() !== day
  ) {
    return null
  }
  return [year, month, day]
}

function formatLocalDate(date: Date): string {
  const y = date.getFullYear()
  const m = String(date.getMonth() + 1).padStart(2, '0')
  const d = String(date.getDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}

function isCourseActiveInWeek(weeksBitmap: number, week: number): boolean {
  if (!Number.isInteger(week) || week < 1 || week > 30) return false
  return ((weeksBitmap >>> (week - 1)) & 1) === 1
}

export function buildTodaySchedule(
  timetable: TimetableData,
  exams: Exam[],
  todos: TodoItem[],
  now: Date = new Date(),
): TodayScheduleSummary {
  const dateStr = formatLocalDate(now)
  const day = now.getDay()
  const weekday = day === 0 ? 7 : day
  const totalWeeks = timetable.term?.totalWeeks && timetable.term.totalWeeks > 0
    ? timetable.term.totalWeeks
    : 18

  const startParts = parseIsoDateParts(timetable.term?.startDate)
  const hasTermStart = startParts !== null
  let currentWeek = 0
  let inTerm = false

  if (startParts) {
    const [sy, sm, sd] = startParts
    const nowUtc = Date.UTC(now.getFullYear(), now.getMonth(), now.getDate())
    const startUtc = Date.UTC(sy, sm - 1, sd)
    const diffDays = Math.floor((nowUtc - startUtc) / 86_400_000)
    currentWeek = Math.floor(diffDays / 7) + 1
    inTerm = currentWeek >= 1 && currentWeek <= totalWeeks
  } else if (
    Number.isInteger(timetable.currentWeek)
    && timetable.currentWeek >= 1
    && timetable.currentWeek <= totalWeeks
  ) {
    currentWeek = timetable.currentWeek
    inTerm = true
  }

  const sectionMap = new Map(timetable.sectionTimes.map((s) => [s.section, s]))
  const courses: TodayCourseItem[] = inTerm
    ? timetable.courses
      .filter((c) => c.dayOfWeek === weekday && isCourseActiveInWeek(c.weeksBitmap, currentWeek))
      .sort((a, b) => a.startSection - b.startSection || a.name.localeCompare(b.name, 'zh-CN'))
      .map((course) => {
        const startSec = sectionMap.get(course.startSection)
        const endSec = sectionMap.get(course.startSection + Math.max(1, course.sectionSpan) - 1)
        return {
          course,
          startTime: startSec?.start ?? '',
          endTime: endSec?.end || startSec?.end || '',
        }
      })
    : []

  const endWindowDate = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 7)
  const endWindowStr = formatLocalDate(endWindowDate)

  const todayExams = exams
    .filter((exam) => exam.examDate.trim() === dateStr)
    .sort((a, b) => a.startTime.localeCompare(b.startTime) || a.courseName.localeCompare(b.courseName, 'zh-CN'))

  const upcomingExams = exams
    .filter((exam) => {
      const normalized = exam.examDate.trim()
      return parseIsoDateParts(normalized) !== null && normalized > dateStr && normalized <= endWindowStr
    })
    .sort((a, b) => a.examDate.localeCompare(b.examDate)
      || a.startTime.localeCompare(b.startTime)
      || a.courseName.localeCompare(b.courseName, 'zh-CN'))

  const pendingTodos = todos
    .filter((todo) => !todo.completed)
    .sort((a, b) => {
      const dueA = a.dueAt?.trim() || ''
      const dueB = b.dueAt?.trim() || ''
      if (dueA && dueB) return dueA.localeCompare(dueB) || a.title.localeCompare(b.title, 'zh-CN')
      if (dueA) return -1
      if (dueB) return 1
      return a.title.localeCompare(b.title, 'zh-CN')
    })

  return {
    dateStr,
    weekday,
    currentWeek,
    totalWeeks,
    inTerm,
    hasTermStart,
    courses,
    todayExams,
    upcomingExams,
    pendingTodos,
  }
}
