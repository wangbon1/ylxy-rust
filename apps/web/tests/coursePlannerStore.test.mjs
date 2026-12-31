import test from 'node:test'
import assert from 'node:assert/strict'
import {
  parseWeeksExpr, detectPlannerConflicts, emptyPlanner, readPlanner, writePlanner,
  plannerStorageKey, validPlannerCourse,
} from '../src/coursePlannerStore.ts'

function course(id, expr, extra = {}) {
  return {
    id, courseName: id, courseCode: 'C1', classCode: 'K1', teacher: '',
    credit: 2, dayOfWeek: 2, startSection: 3, sectionSpan: 2,
    weeksExpr: expr, weeksBitmap: parseWeeksExpr(expr), priority: 'normal', enabled: true, ...extra,
  }
}
function weeks(expr) {
  const bits = parseWeeksExpr(expr)
  return Array.from({ length: 30 }, (_, i) => i + 1).filter(w => (bits & (1 << (w - 1))) !== 0)
}

test('解析连续、单双和跳周及全角符号', () => {
  assert.deepEqual(weeks('1-15(单)周'), [1, 3, 5, 7, 9, 11, 13, 15])
  assert.deepEqual(weeks('1-8(单),10-16(双)'), [1, 3, 5, 7, 10, 12, 14, 16])
  assert.deepEqual(weeks('1-15单'), [1, 3, 5, 7, 9, 11, 13, 15])
  assert.deepEqual(weeks('1-4周'), [1, 2, 3, 4])
  assert.deepEqual(weeks('1-15(单)'), [1, 3, 5, 7, 9, 11, 13, 15])
  assert.deepEqual(weeks('2-16周（双）'), [2, 4, 6, 8, 10, 12, 14, 16])
  assert.deepEqual(weeks('1-3，5，7-8周'), [1, 2, 3, 5, 7, 8])
  assert.deepEqual(weeks('3,5,7'), [3, 5, 7])
  assert.deepEqual(weeks('30'), [30])
  for (const bad of ['', '0', '31', '1-31', '5-2', '1,,2', '1-2abc', '1(未知)', '-1']) {
    assert.equal(parseWeeksExpr(bad), 0, bad)
  }
})

test('冲突按星期、节次、周次精确求交并统计启用学分', () => {
  const odd = course('单周', '1-9(单)')
  const even = course('双周', '2-10(双)', { credit: 3 })
  const jump = course('跳周', '3,6,9', { startSection: 4, sectionSpan: 3 })
  const disabled = course('禁用', '1-10', { enabled: false, credit: 20 })
  const base = [{ id: 'real', name: '真实课', dayOfWeek: 2, startSection: 4, sectionSpan: 1, weeksBitmap: parseWeeksExpr('6,9') }]
  const result = detectPlannerConflicts([odd, even, jump, disabled], base, true)
  assert.equal(result.totalCredits, 7)
  assert.equal(result.conflicts.length, 5)
  assert.ok(!result.conflicts.some(c => c.firstName === '单周' && c.secondName === '双周'))
  assert.deepEqual(result.conflicts.find(c => c.firstName === '单周' && c.secondName === '跳周'), {
    type: 'candidate-candidate', firstName: '单周', secondName: '跳周',
    dayOfWeek: 2, startSection: 4, endSection: 4, overlappingWeeks: [3, 9],
  })
  assert.deepEqual(result.conflicts.find(c => c.firstName === '跳周' && c.type === 'candidate-timetable').overlappingWeeks, [6, 9])
  assert.equal(detectPlannerConflicts([odd, even, jump], base, false).conflicts.length, 2)
  assert.equal(detectPlannerConflicts([odd, even], [], false).conflicts.length, 0)
})

test('三方案持久化与损坏数据保护', () => {
  let raw = null
  const storage = {
    getItem(key) { assert.equal(key, plannerStorageKey); return raw },
    setItem(key, value) { assert.equal(key, plannerStorageKey); raw = value },
  }
  const state = emptyPlanner()
  assert.deepEqual(readPlanner(storage).state, state)
  state.plans.B.courses.push(course('测试', '1-4'))
  state.activePlan = 'B'
  writePlanner(storage, state)
  assert.deepEqual(readPlanner(storage).state, state)
  assert.equal(validPlannerCourse(course('越界', '1', { startSection: 14, sectionSpan: 2 })), false)
  for (const bad of ['{', 'null', '{}', '{"activePlan":"A","plans":{}}']) {
    raw = bad
    const result = readPlanner(storage)
    assert.deepEqual(result.state, emptyPlanner())
    assert.ok(result.warning)
    assert.equal(result.canPersist, false)
    assert.equal(raw, bad)
  }
  assert.equal(readPlanner({ getItem() { throw Error('blocked') } }).canPersist, false)
})
