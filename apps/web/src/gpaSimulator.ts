import type { GpaScale, GpaSummary, Score } from './types.ts'

export interface PlannedCourse {
  id: string
  courseName: string
  credit: number
  scoreRaw: string
}

export interface SimulatorState {
  planned: PlannedCourse[]
  retakeOverrides: Record<string, string>
}

export const simulatorStorageKey = 'ylxy.gpa_simulator.v1'
export function emptySimulator(): SimulatorState {
  return { planned: [], retakeOverrides: {} }
}

const grades: Record<string, number> = {
  '优秀': 95, '优': 95, 'A': 95, 'A+': 95,
  '良好': 85, '良': 85, 'B+': 85, 'B': 85,
  '中等': 75, '中': 75, 'C+': 75, 'C': 75,
  '及格': 65, '合格': 65, 'D': 65, 'P': 65,
  '不及格': 0, '不合格': 0, 'F': 0,
}

export function parseRawScore(raw: string): number | null {
  const s = raw.trim()
  if (!s) return null
  if (Object.prototype.hasOwnProperty.call(grades, s)) return grades[s]
  if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(s)) return null
  const n = Number(s)
  return Number.isFinite(n) ? n : null
}

export function scoreToPoint(score: number, scale: GpaScale): number {
  if (score < 60) return 0
  if (scale === 'standard4') {
    if (score >= 90) return 4
    if (score >= 85) return 3.7
    if (score >= 82) return 3.3
    if (score >= 78) return 3
    if (score >= 75) return 2.7
    if (score >= 72) return 2.3
    if (score >= 68) return 2
    if (score >= 64) return 1.5
    return 1
  }
  const point = scale === 'pku4'
    ? 4 - 3 * (100 - Math.min(100, Math.max(60, score))) ** 2 / 1600
    : Math.min(5, Math.max(1, (score - 50) / 10))
  return Math.round(point * 100) / 100
}

export function validSimScore(raw: string): boolean {
  const n = parseRawScore(raw)
  return n !== null && n >= 0 && n <= 100
}

export function calculateGpaTotals(
  scores: Score[], scale: GpaScale, excludedIds: string[],
  simulation: SimulatorState = emptySimulator(),
): { summary: GpaSummary; weightedPoints: number; credits: number } {
  const excluded = new Set(excludedIds)
  let points = 0, weighted = 0, credits = 0, passed = 0, count = 0, excludedCount = 0
  function add(credit: number, num: number | null) {
    if (!(credit > 0) || num === null) return
    points += scoreToPoint(num, scale) * credit
    weighted += num * credit
    credits += credit
    if (num >= 60) passed += credit
    count++
  }
  for (const s of scores) {
    if (excluded.has(s.id)) { excludedCount++; continue }
    const override = simulation.retakeOverrides[s.id]
    add(s.credit, override !== undefined && validSimScore(override)
      ? parseRawScore(override) : s.scoreNum ?? parseRawScore(s.scoreRaw))
  }
  for (const p of simulation.planned) {
    if (validPlanned(p)) add(p.credit, parseRawScore(p.scoreRaw))
  }
  const round = (n: number, factor: number) => Math.round(n * factor) / factor
  const summary: GpaSummary = {
    scale, gpa: credits > 0 ? round(points / credits, 1000) : 0,
    weightedAvgScore: credits > 0 ? round(weighted / credits, 100) : 0,
    totalCredits: round(credits, 100), passedCredits: round(passed, 100),
    courseCount: count, excludedCount,
  }
  return { summary, weightedPoints: points, credits }
}

export function calculateGpaSummary(
  scores: Score[], scale: GpaScale, excludedIds: string[],
  simulation: SimulatorState = emptySimulator(),
): GpaSummary {
  return calculateGpaTotals(scores, scale, excludedIds, simulation).summary
}

export function solveTargetGpa(input: {
  baseWeightedPoints: number; baseCredits: number; targetGpa: number
  plannedCredits: number; scale: GpaScale
}): { status: 'reachable' | 'already_met' | 'unreachable' | 'invalid'; required?: number } {
  const { baseWeightedPoints, baseCredits, targetGpa, plannedCredits, scale } = input
  const max = scale === 'scale5' ? 5 : 4
  if (![baseWeightedPoints, baseCredits, targetGpa, plannedCredits].every(Number.isFinite)
    || baseWeightedPoints < 0 || baseCredits < 0 || plannedCredits <= 0
    || targetGpa < 0 || targetGpa > max || baseWeightedPoints > baseCredits * max + 1e-9) {
    return { status: 'invalid' }
  }
  const required = (targetGpa * (baseCredits + plannedCredits) - baseWeightedPoints) / plannedCredits
  if (required <= 0) return { status: 'already_met', required }
  if (required > max) return { status: 'unreachable', required }
  return { status: 'reachable', required }
}

function validPlanned(p: PlannedCourse): boolean {
  return typeof p.id === 'string' && !!p.id && typeof p.courseName === 'string'
    && !!p.courseName.trim() && Number.isFinite(p.credit) && p.credit > 0 && p.credit <= 30
    && typeof p.scoreRaw === 'string' && validSimScore(p.scoreRaw)
}

export function readSimulator(storage: Pick<Storage, 'getItem'>): { state: SimulatorState; warning: string } {
  try {
    const raw = storage.getItem(simulatorStorageKey)
    if (raw === null) return { state: emptySimulator(), warning: '' }
    const data = JSON.parse(raw)
    if (!data || !Array.isArray(data.planned) || !data.planned.every((p: PlannedCourse) => p && validPlanned(p))
      || new Set(data.planned.map((p: PlannedCourse) => p.id)).size !== data.planned.length
      || !data.retakeOverrides || typeof data.retakeOverrides !== 'object' || Array.isArray(data.retakeOverrides)
      || !Object.entries(data.retakeOverrides).every(([id, v]) =>
        !!id && typeof v === 'string' && validSimScore(v))) throw new Error('invalid')
    return { state: { planned: data.planned, retakeOverrides: data.retakeOverrides }, warning: '' }
  } catch {
    return { state: emptySimulator(), warning: '本地模拟数据无法读取，已使用空模拟。' }
  }
}

export function writeSimulator(storage: Pick<Storage, 'setItem'>, state: SimulatorState): void {
  storage.setItem(simulatorStorageKey, JSON.stringify(state))
}

export function isValidPlanned(p: PlannedCourse): boolean {
  return validPlanned(p)
}
