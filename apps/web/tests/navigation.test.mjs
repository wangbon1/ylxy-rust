import test from 'node:test'
import assert from 'node:assert/strict'
const storage = new Map()
globalThis.localStorage = { getItem: k => storage.get(k) ?? null, setItem: (k,v) => storage.set(k,v) }
const { parseDock, dockTabs, setDockTab } = await import('../src/navigation.ts')
test('invalid saved navigation falls back safely', () => {
  assert.deepEqual(parseDock('broken'), ['timetable','academic','portal'])
  assert.deepEqual(parseDock('["apps","apps","settings"]'), ['timetable','academic','portal'])
})
test('selection swaps duplicates and persists', () => {
  setDockTab(0, 'academic')
  assert.deepEqual(dockTabs.value, ['academic','timetable','portal'])
  setDockTab(2, 'settings')
  assert.deepEqual(parseDock(storage.get('ylxy-dock')), ['academic','timetable','settings'])
})
