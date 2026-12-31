import type { Course } from './types.ts'

export type PlanId = 'A' | 'B' | 'C'
export type Priority = 'high' | 'normal' | 'backup'
export interface PlannerSlot {
  dayOfWeek: number
  startSection: number
  sectionSpan: number
  weeksExpr: string
  weeksBitmap: number
}
export interface PlannerCourse {
  id: string
  courseName: string
  courseCode: string
  classCode: string
  teacher: string
  credit: number
  slots: PlannerSlot[]
  priority: Priority
  enabled: boolean
}
export interface PlannerPlan {
  showOnTimetable: boolean
  overlayCurrentTimetable: boolean
  courses: PlannerCourse[]
}
export interface PlannerState {
  activePlan: PlanId
  plans: Record<PlanId, PlannerPlan>
}
export interface PlannerConflict {
  type: 'candidate-candidate' | 'candidate-timetable'
  firstName: string
  secondName: string
  dayOfWeek: number
  startSection: number
  endSection: number
  overlappingWeeks: number[]
}

export const plannerStorageKey = 'ylxy.course_planner.v1'
export const planIds: PlanId[] = ['A', 'B', 'C']
export function emptyPlanner(): PlannerState {
  return {
    activePlan: 'A',
    plans: {
      A: { showOnTimetable: true, overlayCurrentTimetable: true, courses: [] },
      B: { showOnTimetable: true, overlayCurrentTimetable: true, courses: [] },
      C: { showOnTimetable: true, overlayCurrentTimetable: true, courses: [] },
    },
  }
}

export function parseWeeksExpr(expr: string): number {
  const parts = expr.trim().replace(/，/g, ',').replace(/（/g, '(').replace(/）/g, ')').replace(/\s+/g, '').replace(/周(?=\()/g, '').split(',')
  const parsed = parts.map(part => part.match(/^(\d+)(?:-(\d+))?(?:\(([单双])\)|([单双]))?周?$/))
  if (parsed.some(m => !m)) return 0
  // A sole parenthesized suffix on the last segment applies to the whole expression.
  const last = parsed[parsed.length - 1]!
  const global = parsed.length > 1 && last[3] && parsed.slice(0, -1).every(m => !m![3] && !m![4]) ? last[3] : ''
  let bitmap = 0
  for (const m of parsed) {
    const start = Number(m![1]), end = Number(m![2] ?? m![1])
    if (start < 1 || end > 30 || end < start) return 0
    const parity = global || m![3] || m![4]
    for (let week = start; week <= end; week++) {
      if ((parity === '单' && week % 2 === 0) || (parity === '双' && week % 2 !== 0)) continue
      bitmap |= 1 << (week - 1)
    }
  }
  return bitmap >>> 0
}


function validSlot(s: PlannerSlot): boolean {
  return !!s && Number.isInteger(s.dayOfWeek) && s.dayOfWeek >= 1 && s.dayOfWeek <= 7
    && Number.isInteger(s.startSection) && s.startSection >= 1 && s.startSection <= 14
    && Number.isInteger(s.sectionSpan) && s.sectionSpan >= 1 && s.sectionSpan <= 6
    && s.startSection + s.sectionSpan - 1 <= 14
    && typeof s.weeksExpr === 'string' && s.weeksBitmap > 0 && s.weeksBitmap === parseWeeksExpr(s.weeksExpr)
}
export function validPlannerCourse(c: PlannerCourse): boolean {
  return !!c && typeof c.id === 'string' && !!c.id
    && typeof c.courseName === 'string' && !!c.courseName.trim()
    && [c.courseCode, c.classCode, c.teacher].every(v => typeof v === 'string')
    && Number.isFinite(c.credit) && c.credit >= 0 && c.credit <= 30
    && Array.isArray(c.slots) && c.slots.length >= 1 && c.slots.length <= 4 && c.slots.every(validSlot)
    && ['high', 'normal', 'backup'].includes(c.priority) && typeof c.enabled === 'boolean'
}

export interface DetailedConflict extends PlannerConflict {
  firstId: string
  secondId: string
}
export function detectPlannerConflicts(planCourses: PlannerCourse[], baseCourses: Course[], overlayCurrent: boolean):
  { conflicts: DetailedConflict[]; conflictingCourseIds: string[]; totalCredits: number } {
  const enabled = planCourses.filter(c => c.enabled)
  const conflicts: DetailedConflict[] = []
  const ids = new Set<string>()
  function compare(a: PlannerCourse, x: PlannerSlot, b: Pick<PlannerSlot, 'dayOfWeek' | 'startSection' | 'sectionSpan' | 'weeksBitmap'>,
    secondId: string, name: string, type: PlannerConflict['type']) {
    if (x.dayOfWeek !== b.dayOfWeek) return
    const bitmap = x.weeksBitmap & b.weeksBitmap
    const start = Math.max(x.startSection, b.startSection)
    const end = Math.min(x.startSection + x.sectionSpan - 1, b.startSection + b.sectionSpan - 1)
    if (!bitmap || start > end) return
    const weeks = Array.from({ length: 30 }, (_, i) => i + 1).filter(w => (bitmap & (1 << (w - 1))) !== 0)
    conflicts.push({ type, firstId: a.id, secondId, firstName: a.courseName, secondName: name,
      dayOfWeek: x.dayOfWeek, startSection: start, endSection: end, overlappingWeeks: weeks })
    ids.add(a.id)
    if (type === 'candidate-candidate') ids.add(secondId)
  }
  for (let i = 0; i < enabled.length; i++) {
    const a = enabled[i]
    for (let k = 0; k < a.slots.length; k++) {
      for (let l = k + 1; l < a.slots.length; l++)
        compare(a, a.slots[k], a.slots[l], a.id, a.courseName, 'candidate-candidate')
      for (let j = i + 1; j < enabled.length; j++)
        for (const slot of enabled[j].slots)
          compare(a, a.slots[k], slot, enabled[j].id, enabled[j].courseName, 'candidate-candidate')
      if (overlayCurrent) for (const base of baseCourses)
        compare(a, a.slots[k], base, base.id, base.name, 'candidate-timetable')
    }
  }
  return { conflicts, conflictingCourseIds: [...ids], totalCredits: enabled.reduce((sum, c) => sum + c.credit, 0) }
}

export function clonePlan(state: PlannerState, fromId: PlanId, toId: PlanId): PlannerState {
  if (fromId === toId) return state
  const copy = JSON.parse(JSON.stringify(state)) as PlannerState
  copy.plans[toId] = JSON.parse(JSON.stringify(state.plans[fromId])) as PlannerPlan
  copy.plans[toId].courses.forEach(c => {
    c.id = typeof globalThis.crypto?.randomUUID === 'function'
      ? globalThis.crypto.randomUUID()
      : Date.now().toString(36) + '-' + Math.random().toString(36).slice(2)
  })
  return copy
}
export function summarizePlans(state: PlannerState, baseCourses: Course[]) {
  return planIds.map(id => {
    const plan = state.plans[id]
    const analysis = detectPlannerConflicts(plan.courses, baseCourses, plan.overlayCurrentTimetable)
    return { id, count: plan.courses.filter(c => c.enabled).length, totalCredits: analysis.totalCredits, conflicts: analysis.conflicts.length }
  })
}

export function readPlanner(storage: Pick<Storage, 'getItem'>): {
  state: PlannerState; warning: string; canPersist: boolean
} {
  try {
    const raw = storage.getItem(plannerStorageKey)
    if (raw === null) return { state: emptyPlanner(), warning: '', canPersist: true }
    const data = JSON.parse(raw)
    if (!data || !planIds.includes(data.activePlan) || !data.plans) throw new Error('invalid')
    for (const id of planIds) {
      const plan = data.plans[id]
      if (!plan || typeof plan.overlayCurrentTimetable !== 'boolean' || !Array.isArray(plan.courses)) throw new Error('invalid')
      if (plan.showOnTimetable === undefined) plan.showOnTimetable = true
      if (typeof plan.showOnTimetable !== 'boolean') throw new Error('invalid')
      plan.courses = plan.courses.map((c: PlannerCourse & PlannerSlot) => {
        if (!c || c.slots !== undefined) return c
        const { dayOfWeek, startSection, sectionSpan, weeksExpr, weeksBitmap, ...rest } = c
        return { ...rest, slots: [{ dayOfWeek, startSection, sectionSpan, weeksExpr, weeksBitmap }] }
      })
      if (!plan.courses.every(validPlannerCourse) || new Set(plan.courses.map((c: PlannerCourse) => c.id)).size !== plan.courses.length)
        throw new Error('invalid')
    }
    return { state: data as PlannerState, warning: '', canPersist: true }
  } catch {
    return { state: emptyPlanner(), warning: '本地选课方案无法读取，已使用默认方案，原存储已保留。', canPersist: false }
  }
}
export function writePlanner(storage: Pick<Storage, 'setItem'>, state: PlannerState): void {
  storage.setItem(plannerStorageKey, JSON.stringify(state))
}

export function parsePastedCourseText(raw: string): {
  draft: PlannerCourse; matchedFields: string[]; warning: string
} {
  const text = raw.replace(/[（]/g, '(').replace(/[）]/g, ')').replace(/[｛]/g, '{').replace(/[｝]/g, '}')
  const slots: PlannerSlot[] = []
  const re = /(?:星期|周)([一二三四五六日天])\s*第?\s*(\d{1,2})(?:\s*[-－至–]\s*(\d{1,2}))?\s*节\s*[\s({\[]*(\d+[\d,，\-]*(?:周)?(?:\([单双]\)|[单双])?周?)/g
  for (const m of text.matchAll(re)) {
    const weeksExpr = m[4].trim()
    const startSection = Number(m[2]), sectionSpan = Number(m[3] || m[2]) - startSection + 1
    const slot = { dayOfWeek: '一二三四五六日'.indexOf(m[1] === '天' ? '日' : m[1]) + 1,
      startSection, sectionSpan, weeksExpr, weeksBitmap: parseWeeksExpr(weeksExpr) }
    if (validSlot(slot) && slots.length < 4) slots.push(slot)
  }
  const creditMatch = text.match(/(\d+(?:\.\d+)?)\s*学分/) || text.match(/学分\s*[:：]?\s*(\d+(?:\.\d+)?)/)
  const teacher = text.match(/(?:授课教师|任课教师|教师|老师)\s*[:：\t ]\s*([\p{Script=Han}·]{2,12})/u)?.[1] ?? ''
  const courseCode = text.match(/课程(?:编号|代码|号)\s*[:：\t ]\s*([A-Za-z0-9-]{6,24})/)?.[1] ?? ''
  const classCode = text.match(/教学班(?:编号|代码|号)\s*[:：\t ]\s*([A-Za-z0-9-]{6,24})/)?.[1] ?? ''
  const named = text.match(/课程(?:名称|名)\s*[:：\t ]\s*([^\t\n\r,，]+)/)?.[1]?.trim()
  const first = text.split(/[\t\n\r]/).map(x => x.trim()).find(x =>
    x && !/(?:星期|周[一二三四五六日天]|学分|课程号|教学班号|教师|课程名称)/.test(x)) ?? ''
  const courseName = named || first
  const draft: PlannerCourse = { id: '', courseName, courseCode, classCode, teacher,
    credit: creditMatch ? Number(creditMatch[1]) : 1, slots, priority: 'normal', enabled: true }
  const matchedFields = [
    ...(courseName ? ['课程名'] : []), ...(creditMatch ? ['学分'] : []),
    ...(teacher ? ['教师'] : []), ...(courseCode ? ['课程号'] : []),
    ...(classCode ? ['教学班号'] : []), ...(slots.length ? ['上课时间'] : []),
  ]
  return { draft, matchedFields, warning: '请核对识别结果，补全缺失字段和时间段后保存。' }
}
