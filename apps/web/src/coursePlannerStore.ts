import type { Course } from './types.ts'

export type PlanId = 'A' | 'B' | 'C'
export type Priority = 'high' | 'normal' | 'backup'
export interface PlannerCourse {
  id: string
  courseName: string
  courseCode: string
  classCode: string
  teacher: string
  credit: number
  dayOfWeek: number
  startSection: number
  sectionSpan: number
  weeksExpr: string
  weeksBitmap: number
  priority: Priority
  enabled: boolean
}
export interface PlannerPlan {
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
      A: { overlayCurrentTimetable: true, courses: [] },
      B: { overlayCurrentTimetable: true, courses: [] },
      C: { overlayCurrentTimetable: true, courses: [] },
    },
  }
}

export function parseWeeksExpr(expr: string): number {
  let text = expr.trim().replace(/，/g, ',').replace(/（/g, '(').replace(/）/g, ')')
  text = text.replace(/\s+/g, '')
  const parity = text.match(/\((单|双)\)$/)?.[1]
  if (parity) text = text.slice(0, -3)
  text = text.replace(/周$/, '')
  if (!text) return 0
  let bitmap = 0
  for (const part of text.split(',')) {
    const match = part.match(/^(\d+)(?:-(\d+))?$/)
    if (!match) return 0
    const start = Number(match[1]), end = Number(match[2] ?? match[1])
    if (!Number.isInteger(start) || !Number.isInteger(end) || start < 1 || end > 30 || end < start) return 0
    for (let week = start; week <= end; week++) {
      if ((parity === '单' && week % 2 === 0) || (parity === '双' && week % 2 !== 0)) continue
      bitmap |= 1 << (week - 1)
    }
  }
  return bitmap >>> 0
}

export function validPlannerCourse(c: PlannerCourse): boolean {
  return !!c && typeof c.id === 'string' && !!c.id
    && typeof c.courseName === 'string' && !!c.courseName.trim()
    && [c.courseCode, c.classCode, c.teacher, c.weeksExpr].every(v => typeof v === 'string')
    && Number.isFinite(c.credit) && c.credit >= 0 && c.credit <= 30
    && Number.isInteger(c.dayOfWeek) && c.dayOfWeek >= 1 && c.dayOfWeek <= 7
    && Number.isInteger(c.startSection) && c.startSection >= 1 && c.startSection <= 14
    && Number.isInteger(c.sectionSpan) && c.sectionSpan >= 1 && c.sectionSpan <= 6
    && c.startSection + c.sectionSpan - 1 <= 14
    && c.weeksBitmap > 0 && c.weeksBitmap === parseWeeksExpr(c.weeksExpr)
    && ['high', 'normal', 'backup'].includes(c.priority) && typeof c.enabled === 'boolean'
}

export function detectPlannerConflicts(
  planCourses: PlannerCourse[], baseCourses: Course[], overlayCurrent: boolean,
): { conflicts: PlannerConflict[]; totalCredits: number } {
  const enabled = planCourses.filter(c => c.enabled)
  const conflicts: PlannerConflict[] = []
  function compare(a: PlannerCourse, b: {
    dayOfWeek: number; startSection: number; sectionSpan: number; weeksBitmap: number
  }, name: string, type: PlannerConflict['type']) {
    if (a.dayOfWeek !== b.dayOfWeek) return
    const bitmap = a.weeksBitmap & b.weeksBitmap
    const start = Math.max(a.startSection, b.startSection)
    const end = Math.min(a.startSection + a.sectionSpan - 1, b.startSection + b.sectionSpan - 1)
    if (!bitmap || start > end) return
    const weeks = Array.from({ length: 30 }, (_, i) => i + 1).filter(w => (bitmap & (1 << (w - 1))) !== 0)
    if (weeks.length) conflicts.push({
      type, firstName: a.courseName, secondName: name, dayOfWeek: a.dayOfWeek,
      startSection: start, endSection: end, overlappingWeeks: weeks,
    })
  }
  for (let i = 0; i < enabled.length; i++) {
    for (let j = i + 1; j < enabled.length; j++) {
      compare(enabled[i], enabled[j], enabled[j].courseName, 'candidate-candidate')
    }
    if (overlayCurrent) {
      for (const base of baseCourses) compare(enabled[i], base, base.name, 'candidate-timetable')
    }
  }
  return { conflicts, totalCredits: enabled.reduce((sum, c) => sum + c.credit, 0) }
}

export function readPlanner(storage: Pick<Storage, 'getItem'>): {
  state: PlannerState; warning: string; canPersist: boolean
} {
  try {
    const raw = storage.getItem(plannerStorageKey)
    if (raw === null) return { state: emptyPlanner(), warning: '', canPersist: true }
    const data = JSON.parse(raw)
    if (!data || !planIds.includes(data.activePlan) || !data.plans || !planIds.every(id => {
      const plan = data.plans[id]
      return plan && typeof plan.overlayCurrentTimetable === 'boolean' && Array.isArray(plan.courses)
        && plan.courses.every(validPlannerCourse)
        && new Set(plan.courses.map((c: PlannerCourse) => c.id)).size === plan.courses.length
    })) throw new Error('invalid')
    return { state: data as PlannerState, warning: '', canPersist: true }
  } catch {
    return { state: emptyPlanner(), warning: '本地选课方案无法读取，已使用默认方案，原存储已保留。', canPersist: false }
  }
}

export function writePlanner(storage: Pick<Storage, 'setItem'>, state: PlannerState): void {
  storage.setItem(plannerStorageKey, JSON.stringify(state))
}
