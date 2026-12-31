import test from 'node:test'
import assert from 'node:assert/strict'
import {
  PENDING_CAMPUS_SERVICES,
  VERIFIED_BUILTIN_SERVICES,
  buildTodaySchedule,
  filterAvailableBuiltinServices,
  filterPendingServices,
  findBuiltinServiceTitle,
} from '../src/servicesCatalog.ts'

test('VERIFIED_BUILTIN_SERVICES 包含已核验的 10 个 ID 及正确启动通道', () => {
  const byId = Object.fromEntries(VERIFIED_BUILTIN_SERVICES.map((item) => [item.id, item]))
  assert.deepEqual(Object.keys(byId).sort(), [
    'builtin:campus-map',
    'builtin:hqbx',
    'builtin:jwxt',
    'builtin:library-borrow',
    'builtin:library-opac',
    'builtin:mail',
    'builtin:xuexitong',
    'builtin:yjsgl',
    'builtin:ywtb',
    'public-guide:service-hall',
  ])
  assert.equal(byId['builtin:jwxt'].lane, 'in_app')
  assert.equal(byId['builtin:yjsgl'].lane, 'in_app')
  assert.equal(byId['builtin:yjsgl'].description, '研究生院应用平台 · CAS 免登入口')
  assert.equal(byId['builtin:ywtb'].lane, 'in_app')
  for (const id of [
    'builtin:campus-map',
    'builtin:hqbx',
    'builtin:library-borrow',
    'builtin:library-opac',
    'builtin:xuexitong',
    'builtin:mail',
    'public-guide:service-hall',
  ]) {
    assert.equal(byId[id].lane, 'external')
  }
})

test('findBuiltinServiceTitle 支持内置 ID、兼容别名与未知 ID', () => {
  assert.equal(findBuiltinServiceTitle('builtin:jwxt'), '教务系统')
  assert.equal(findBuiltinServiceTitle('builtin:ywtb'), '一网通办')
  assert.equal(findBuiltinServiceTitle('builtin:mail'), '学院邮箱')
  assert.equal(findBuiltinServiceTitle('public-guide:network-repair'), '网络报修平台')
  assert.equal(findBuiltinServiceTitle('unknown:service'), undefined)
})

test('filterAvailableBuiltinServices 去重、按模式门控并支持搜索与分类筛选', () => {
  const syncedApps = [
    { id: '1', title: ' 教务系统 ', category: '教学教务', url: '', iconKey: 'door', description: '', pinned: false, sortOrder: 0 },
  ]
  assert.deepEqual(filterAvailableBuiltinServices(syncedApps, '', '全部', 'mock'), [])
  assert.deepEqual(filterAvailableBuiltinServices(syncedApps, '', '全部', undefined), [])

  const all = filterAvailableBuiltinServices(syncedApps, '', '全部', 'ylu_web')
  assert.equal(all.some((s) => s.id === 'builtin:jwxt'), false)
  assert.equal(all.length, VERIFIED_BUILTIN_SERVICES.length - 1)

  const teaching = filterAvailableBuiltinServices(syncedApps, '', '教学教务', 'ylu_web')
  assert.deepEqual(teaching.map((s) => s.id), ['builtin:yjsgl'])

  const mailOnly = filterAvailableBuiltinServices(syncedApps, '网易企业邮', '全部', 'ylu_web')
  assert.deepEqual(mailOnly.map((s) => s.id), ['builtin:mail'])
})

test('filterPendingServices 在实网未匹配时返回 4 项，在 mock/非全部分类/已匹配时隐藏', () => {
  assert.equal(PENDING_CAMPUS_SERVICES.length, 4)
  assert.deepEqual(filterPendingServices([], '', '全部', 'mock'), [])
  assert.deepEqual(filterPendingServices([], '', '教学教务', 'ylu_web'), [])

  const unmatched = filterPendingServices([], '', '全部', 'ylu_web')
  assert.deepEqual(unmatched.map((item) => [item.title, item.status]), [
    ['借阅报告', '无独立页 · 个人中心含借阅图表'],
    ['校园接诉即办', '校内App专用'],
    ['问卷调查', '待核实入口'],
    ['同学寄语', '待核实入口'],
  ])

  const syncedApps = [
    { id: '2', title: '问卷调查 ', category: '校园生活', url: '', iconKey: 'globe', description: '', pinned: false, sortOrder: 0 },
  ]
  const afterSync = filterPendingServices(syncedApps, '', '全部', 'ylu_web')
  assert.equal(afterSync.length, 3)
  assert.equal(afterSync.some((item) => item.title === '问卷调查'), false)

  const searched = filterPendingServices(syncedApps, '核实入口', '全部', 'ylu_web')
  assert.deepEqual(searched.map((item) => item.title), ['同学寄语'])
})

test('buildTodaySchedule 正确计算教学周、课程位图、非教学周、考试窗口与待办排序', () => {
  const timetable = {
    term: { termId: '2026-1', label: '2026秋', startDate: '2026-09-07', totalWeeks: 18, isCurrent: true },
    terms: [],
    currentWeek: 1,
    sectionTimes: [
      { section: 1, start: '08:00', end: '08:45' },
      { section: 2, start: '08:55', end: '09:40' },
      { section: 3, start: '10:00', end: '10:45' },
      { section: 4, start: '10:55', end: '11:40' },
    ],
    courses: [
      // Active in week 2 (bit 1) on Wednesday (day 3)
      { id: 'c-late', termId: '2026-1', name: '高等数学', teacher: '张老师', location: 'A101', dayOfWeek: 3, startSection: 3, sectionSpan: 2, weeksBitmap: 0b10, colorIndex: 0, note: '' },
      { id: 'c-early', termId: '2026-1', name: '线性代数', teacher: '李老师', location: 'B202', dayOfWeek: 3, startSection: 1, sectionSpan: 2, weeksBitmap: 0b11, colorIndex: 1, note: '' },
      // Only week 1 (bit 0) -> excluded in week 2
      { id: 'c-w1', termId: '2026-1', name: '仅第1周课', teacher: '', location: '', dayOfWeek: 3, startSection: 1, sectionSpan: 1, weeksBitmap: 0b01, colorIndex: 2, note: '' },
      // Different weekday
      { id: 'c-thu', termId: '2026-1', name: '周四课程', teacher: '', location: '', dayOfWeek: 4, startSection: 1, sectionSpan: 2, weeksBitmap: 0b10, colorIndex: 3, note: '' },
    ],
  }

  const exams = [
    { id: 'e-past', termId: '2026-1', courseName: '已结束', examDate: '2026-09-15', startTime: '09:00', endTime: '11:00', location: 'C1', seatNo: '', note: '' },
    { id: 'e-t2', termId: '2026-1', courseName: '今日晚场', examDate: '2026-09-16', startTime: '14:00', endTime: '16:00', location: 'C2', seatNo: '12', note: '' },
    { id: 'e-t1', termId: '2026-1', courseName: '今日早场', examDate: '2026-09-16', startTime: '08:30', endTime: '10:30', location: 'C3', seatNo: '05', note: '' },
    { id: 'e-u7', termId: '2026-1', courseName: '第7天考试', examDate: '2026-09-23', startTime: '10:00', endTime: '12:00', location: 'C4', seatNo: '', note: '' },
    { id: 'e-u2', termId: '2026-1', courseName: '近2天考试', examDate: '2026-09-18', startTime: '09:00', endTime: '11:00', location: 'C5', seatNo: '', note: '' },
    { id: 'e-u8', termId: '2026-1', courseName: '第8天考试', examDate: '2026-09-24', startTime: '09:00', endTime: '11:00', location: 'C6', seatNo: '', note: '' },
  ]

  const todos = [
    { id: 't-done', source: 'portal', title: '已完成', category: '教务', completed: true, dueAt: '2026-09-16', targetUrl: '' },
    { id: 't-nodue', source: 'portal', title: '无截止日期', category: '校内', completed: false, dueAt: null, targetUrl: '' },
    { id: 't-late', source: 'portal', title: '较晚截止', category: '教务', completed: false, dueAt: '2026-09-20', targetUrl: '' },
    { id: 't-early', source: 'portal', title: '较早截止', category: '教务', completed: false, dueAt: '2026-09-17', targetUrl: '' },
  ]

  // 2026-09-16 is Wednesday, week 2 from 2026-09-07 (Monday)
  const summary = buildTodaySchedule(timetable, exams, todos, new Date(2026, 8, 16, 10, 0))
  assert.equal(summary.dateStr, '2026-09-16')
  assert.equal(summary.weekday, 3)
  assert.equal(summary.currentWeek, 2)
  assert.equal(summary.inTerm, true)
  assert.equal(summary.hasTermStart, true)
  assert.deepEqual(summary.courses.map((c) => [c.course.id, c.startTime, c.endTime]), [
    ['c-early', '08:00', '09:40'],
    ['c-late', '10:00', '11:40'],
  ])
  assert.deepEqual(summary.todayExams.map((e) => e.id), ['e-t1', 'e-t2'])
  assert.deepEqual(summary.upcomingExams.map((e) => e.id), ['e-u2', 'e-u7'])
  assert.deepEqual(summary.pendingTodos.map((t) => t.id), ['t-early', 't-late', 't-nodue'])

  // Before term start
  const before = buildTodaySchedule(timetable, exams, todos, new Date(2026, 8, 1, 9, 0))
  assert.equal(before.inTerm, false)
  assert.equal(before.courses.length, 0)

  // After totalWeeks (week 19+)
  const after = buildTodaySchedule(timetable, exams, todos, new Date(2027, 0, 20, 9, 0))
  assert.equal(after.inTerm, false)
  assert.equal(after.courses.length, 0)

  // Fallback when startDate is missing/invalid
  const fallback = buildTodaySchedule(
    { ...timetable, term: null, currentWeek: 2 },
    [],
    [],
    new Date(2026, 8, 16, 9, 0),
  )
  assert.equal(fallback.hasTermStart, false)
  assert.equal(fallback.inTerm, true)
  assert.equal(fallback.currentWeek, 2)
  assert.deepEqual(fallback.courses.map((c) => c.course.id), ['c-early', 'c-late'])
})
