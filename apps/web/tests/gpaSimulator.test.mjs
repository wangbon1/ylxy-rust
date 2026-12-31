import test from 'node:test'
import assert from 'node:assert/strict'
import {
  scoreToPoint, parseRawScore, calculateGpaSummary, solveTargetGpa,
  readSimulator, writeSimulator, simulatorStorageKey, emptySimulator, isValidPlanned,
} from '../src/gpaSimulator.ts'

test('绩点阶梯与公式边界', () => {
  const scores = [0, 59.9, 60, 64, 75, 85, 90, 100]
  for (const [scale, expected] of [
    ['standard4', [0, 0, 1, 1.5, 2.7, 3.7, 4, 4]],
    ['pku4', [0, 0, 1, 1.57, 2.83, 3.58, 3.81, 4]],
    ['scale5', [0, 0, 1, 1.4, 2.5, 3.5, 4, 5]],
  ]) assert.deepEqual(scores.map(n => scoreToPoint(n, scale)), expected)
  for (const [raw, value] of [
    ['优秀', 95], ['优', 95], ['A', 95], ['A+', 95], ['良好', 85], ['良', 85],
    ['B+', 85], ['B', 85], ['中等', 75], ['中', 75], ['C+', 75], ['C', 75],
    ['及格', 65], ['合格', 65], ['D', 65], ['P', 65], ['不及格', 0], ['不合格', 0], ['F', 0],
    [' 59.9 ', 59.9], ['', null], ['未知', null],
  ]) assert.equal(parseRawScore(raw), value)
})

test('新课、重修和排除不修改真实成绩', () => {
  const scores = [
    { id: 'a', credit: 2, scoreRaw: '60', scoreNum: 60 },
    { id: 'b', credit: 2, scoreRaw: '90', scoreNum: 90 },
  ]
  const original = structuredClone(scores)
  const sim = { planned: [{ id: 'p', courseName: '新课', credit: 2, scoreRaw: '85' }], retakeOverrides: { a: '90' } }
  assert.equal(calculateGpaSummary(scores, 'standard4', []).gpa, 2.5)
  const result = calculateGpaSummary(scores, 'standard4', ['b'], sim)
  assert.equal(result.gpa, 3.85)
  assert.equal(result.totalCredits, 4)
  assert.equal(result.weightedAvgScore, 87.5)
  assert.equal(result.excludedCount, 1)
  assert.deepEqual(scores, original)
  assert.equal(isValidPlanned({ ...sim.planned[0], credit: 31 }), false)
})

test('目标反推状态', () => {
  assert.notEqual(solveTargetGpa({ baseWeightedPoints: 4.0000000001, baseCredits: 1, targetGpa: 4, plannedCredits: 1, scale: 'standard4' }).status, 'invalid')
  const base = { baseWeightedPoints: 30, baseCredits: 10, targetGpa: 3.2, plannedCredits: 5, scale: 'standard4' }
  assert.equal(solveTargetGpa(base).status, 'reachable')
  assert.ok(Math.abs(solveTargetGpa(base).required - 3.6) < 1e-9)
  assert.equal(solveTargetGpa({ ...base, targetGpa: 2 }).status, 'already_met')
  assert.equal(solveTargetGpa({ ...base, targetGpa: 4 }).status, 'unreachable')
  for (const plannedCredits of [0, -1, NaN]) {
    assert.equal(solveTargetGpa({ ...base, plannedCredits }).status, 'invalid')
  }
})

test('损坏存储安全回退并提示', () => {
  let raw = null
  const storage = {
    getItem(key) { assert.equal(key, simulatorStorageKey); return raw },
    setItem(key, value) { assert.equal(key, simulatorStorageKey); raw = value },
  }
  assert.deepEqual(readSimulator(storage).state, emptySimulator())
  for (const bad of ['{', 'null', '{"planned":[{}],"retakeOverrides":{}}', '{"planned":[],"retakeOverrides":{"a":"999"}}']) {
    raw = bad
    const result = readSimulator(storage)
    assert.deepEqual(result.state, emptySimulator())
    assert.ok(result.warning)
  }
  writeSimulator(storage, { planned: [], retakeOverrides: { a: '良好' } })
  assert.deepEqual(readSimulator(storage).state.retakeOverrides, { a: '良好' })
  assert.ok(readSimulator({ getItem() { throw Error('blocked') } }).warning)
})
