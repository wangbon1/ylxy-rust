import test from 'node:test'
import assert from 'node:assert/strict'
import { parseWeeksExpr, detectPlannerConflicts, emptyPlanner, readPlanner, writePlanner,
  plannerStorageKey, validPlannerCourse, clonePlan, summarizePlans, parsePastedCourseText } from '../src/coursePlannerStore.ts'

function weeks(expr) {
  const bits = parseWeeksExpr(expr)
  return Array.from({ length: 30 }, (_, i) => i + 1).filter(w => (bits & (1 << (w - 1))) !== 0)
}
function slot(expr, extra = {}) {
  return { dayOfWeek: 2, startSection: 3, sectionSpan: 2, weeksExpr: expr, weeksBitmap: parseWeeksExpr(expr), ...extra }
}
function course(id, expr, extra = {}) {
  return { id, courseName: id, courseCode: 'C1', classCode: 'K1', teacher: '', credit: 2,
    slots: [slot(expr)], priority: 'normal', enabled: true, ...extra }
}
test('周次边界与单双跳周', () => {
  assert.deepEqual(weeks('1-15(单)周'), [1,3,5,7,9,11,13,15])
  assert.deepEqual(weeks('1-8(单),10-16(双)'), [1,3,5,7,10,12,14,16])
  assert.deepEqual(weeks('1-15单'), [1,3,5,7,9,11,13,15])
  assert.deepEqual(weeks('1-4周'), [1,2,3,4])
  assert.deepEqual(weeks('2-16周（双）'), [2,4,6,8,10,12,14,16])
  assert.deepEqual(weeks('1-3，5，7-8周'), [1,2,3,5,7,8])
  assert.deepEqual(weeks('3,5,7'), [3,5,7])
  assert.deepEqual(weeks('30'), [30])
  for (const bad of ['', '0', '31', '1-31', '5-2', '1,,2', '1-2abc', '1(未知)', '-1']) assert.equal(parseWeeksExpr(bad), 0)
})
test('多段冲突与课程学分去重', () => {
  const a = course('甲', '1-9(单)', { slots: [slot('1-9(单)'), slot('2-10(双)', { dayOfWeek: 4 })] })
  const b = course('乙', '2-10(双)', { credit: 3, slots: [slot('2-10(双)', { dayOfWeek: 4 })] })
  const base = [{ id: 'real', name: '真实课', ...slot('3', { startSection: 4 }) }]
  const r = detectPlannerConflicts([a,b], base, true)
  assert.equal(r.totalCredits, 5)
  assert.equal(r.conflicts.length, 2)
  assert.deepEqual(new Set(r.conflictingCourseIds), new Set(['甲','乙']))
  assert.equal(detectPlannerConflicts([a,b], base, false).conflicts.length, 1)
  assert.equal(detectPlannerConflicts([course('自冲突','1',{slots:[slot('1'),slot('1')]})], [], false).conflicts.length, 1)
  assert.equal(validPlannerCourse(course('越界','1',{slots:[slot('1',{startSection:14})]})), false)
})
test('旧数据迁移和损坏保护', () => {
  const state = emptyPlanner()
  const old = { ...course('旧','1-4'), ...slot('1-4') }
  delete old.slots
  state.plans.B.courses.push(old)
  delete state.plans.B.showOnTimetable
  let raw = JSON.stringify(state)
  const storage = { getItem(k) { assert.equal(k, plannerStorageKey); return raw }, setItem(k,v) { raw=v } }
  const loaded = readPlanner(storage)
  assert.equal(loaded.canPersist, true)
  assert.deepEqual(loaded.state.plans.B.courses[0].slots, [slot('1-4')])
  assert.equal(loaded.state.plans.B.showOnTimetable, true)
  writePlanner(storage, loaded.state)
  assert.deepEqual(readPlanner(storage).state, loaded.state)
  for (const bad of ['{','null','{}','{"activePlan":"A","plans":{}}']) {
    raw=bad
    assert.equal(readPlanner(storage).canPersist, false)
    assert.equal(raw,bad)
  }
  assert.equal(readPlanner({getItem(){throw Error('blocked')}}).canPersist,false)
})
test('克隆独立且方案统计', () => {
  const s=emptyPlanner()
  s.plans.A.courses.push(course('甲','1-4'))
  const c=clonePlan(s,'A','B')
  assert.notEqual(c.plans.B.courses[0].id,s.plans.A.courses[0].id)
  c.plans.B.courses[0].slots[0].startSection=8
  assert.equal(s.plans.A.courses[0].slots[0].startSection,3)
  assert.deepEqual(summarizePlans(c,[]).map(x=>[x.count,x.totalCredits,x.conflicts]),[[1,2,0],[1,2,0],[0,0,0]])
})
test('粘贴识别多段与不完整文本', () => {
  const r=parsePastedCourseText('课程名称：线性代数\n3.0学分\n教师：张三\n课程号：ABC12345\n教学班号：K123456\n星期二第3-4节{1-16周} 周四第7-8节(1-15周(单)) 周一第1-2节 1-8,10-16周')
  assert.equal(r.draft.courseName,'线性代数')
  assert.equal(r.draft.credit,3)
  assert.equal(r.draft.teacher,'张三')
  assert.equal(r.draft.courseCode,'ABC12345')
  assert.equal(r.draft.classCode,'K123456')
  assert.equal(r.draft.slots.length,3)
  assert.deepEqual(r.draft.slots.map(s=>s.dayOfWeek),[2,4,1])
  assert.equal(parsePastedCourseText('周三 5-6节 2-16(双)').draft.slots.length,1)
  assert.ok(parsePastedCourseText('课程名称：物理').warning)
})

test('无 randomUUID 时克隆仍生成独立 ID', () => {
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, 'crypto')
  try {
    Object.defineProperty(globalThis, 'crypto', { value: {}, configurable: true })
    const state = emptyPlanner()
    state.plans.A.courses.push(course('甲', '1-4'), course('乙', '1-4'))
    const cloned = clonePlan(state, 'A', 'B')
    const ids = cloned.plans.B.courses.map(c => c.id)
    assert.equal(new Set(ids).size, 2)
    assert.ok(ids.every(id => !state.plans.A.courses.some(c => c.id === id)))
  } finally {
    if (descriptor) Object.defineProperty(globalThis, 'crypto', descriptor)
    else Reflect.deleteProperty(globalThis, 'crypto')
  }
})
