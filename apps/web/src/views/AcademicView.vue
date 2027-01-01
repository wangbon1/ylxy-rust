<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { Exam, GpaScale, GpaSummary, ModuleSyncStatus, ProviderMode, Score } from '../types'
import { api, downloadOrShareIcs } from '../api/client'
import {
  calculateGpaSummary, calculateGpaTotals, emptySimulator, isValidPlanned,
  readSimulator, solveTargetGpa, validSimScore, writeSimulator,
  type PlannedCourse, type SimulatorState,
} from '../gpaSimulator'
import AppIcon from '../components/AppIcon.vue'

const props = defineProps<{
  scores: Score[]
  initialGpa: GpaSummary
  exams: Exam[]
  moduleStatuses: ModuleSyncStatus[]
  authMode?: ProviderMode
  syncing?: boolean
}>()

const emit = defineEmits<{
  (e: 'toast', msg: string, kind?: 'info' | 'error'): void
  (e: 'scoresUpdated', items: Score[]): void
  (e: 'examsUpdated', items: Exam[]): void
  (e: 'sync'): void
}>()

const subTab = ref<'scores' | 'exams'>('scores')
const examForm = ref<Exam | null>(null)
const examBusy = ref(false)
const deleteExamId = ref('')

function editExam(exam?: Exam) {
  deleteExamId.value = ''
  examForm.value = exam ? { ...exam } : {
    id: '', termId: 'local', courseName: '', examDate: '', startTime: '',
    endTime: '', location: '', seatNo: '', note: '',
  }
}

async function saveExam() {
  if (!examForm.value || examBusy.value) return
  examBusy.value = true
  try {
    const form = examForm.value
    emit('examsUpdated', await api.saveLocalExam({ ...form, id: form.id || undefined }))
    api.refreshWidget()
    examForm.value = null
  } catch (err) {
    emit('toast', '保存考试失败：' + String(err), 'error')
  } finally {
    examBusy.value = false
  }
}

async function deleteExam(id: string) {
  if (examBusy.value) return
  if (deleteExamId.value !== id) { deleteExamId.value = id; return }
  examBusy.value = true
  try {
    emit('examsUpdated', await api.deleteLocalExam(id))
    api.refreshWidget()
    deleteExamId.value = ''
    if (examForm.value?.id === id) examForm.value = null
  } catch (err) {
    emit('toast', '删除考试失败：' + String(err), 'error')
  } finally {
    examBusy.value = false
  }
}
const scale = ref<GpaScale>(props.initialGpa.scale || 'standard4')
const selectedTerm = ref<string>('all')
const excludedIds = ref<string[]>([])
const simulator = ref<SimulatorState>(emptySimulator())
const simulatorWarning = ref('')
try {
  const loaded = readSimulator(window.localStorage)
  simulator.value = loaded.state
  simulatorWarning.value = loaded.warning
} catch {
  simulatorWarning.value = '无法访问本地模拟存储。'
}
watch(simulator, (state) => {
  try {
    writeSimulator(window.localStorage, state)
    simulatorWarning.value = ''
  } catch {
    simulatorWarning.value = '模拟数据保存失败，当前修改仅在本次会话有效。'
  }
}, { deep: true })

const draft = ref<PlannedCourse>({ id: '', courseName: '', credit: 1, scoreRaw: '' })
const overrideDrafts = ref<Record<string, string>>({ ...simulator.value.retakeOverrides })
const simError = ref('')
const targetGpa = ref(3.5)
const plannedCredits = ref(10)
const simTotals = computed(() =>
  calculateGpaTotals(filteredScores.value, scale.value, excludedIds.value, simulator.value))
const currentSummary = computed(() =>
  calculateGpaSummary(filteredScores.value, scale.value, excludedIds.value))
const targetResult = computed(() => solveTargetGpa({
  baseWeightedPoints: simTotals.value.weightedPoints,
  baseCredits: simTotals.value.credits,
  targetGpa: Number(targetGpa.value),
  plannedCredits: Number(plannedCredits.value),
  scale: scale.value,
}))
function savePlanned() {
  const item = { ...draft.value, courseName: draft.value.courseName.trim(),
    scoreRaw: draft.value.scoreRaw.trim(), id: draft.value.id || Date.now().toString(36) + Math.random().toString(36).slice(2) }
  if (!isValidPlanned(item)) {
    simError.value = '请填写课程名、0 至 30 之间的正数学分及有效成绩。'
    return
  }
  const index = simulator.value.planned.findIndex((p) => p.id === item.id)
  if (index < 0) simulator.value.planned.push(item)
  else simulator.value.planned.splice(index, 1, item)
  draft.value = { id: '', courseName: '', credit: 1, scoreRaw: '' }
  simError.value = ''
}
function setOverride(id: string, event: Event) {
  const raw = (event.target as HTMLInputElement).value
  overrideDrafts.value[id] = raw
  const value = raw.trim()
  if (!value) {
    delete simulator.value.retakeOverrides[id]
    simError.value = ''
  } else if (validSimScore(value)) {
    simulator.value.retakeOverrides[id] = value
    simError.value = ''
  } else simError.value = '模拟成绩须为 0–100 或有效等级。'
}
function resetSimulator() {
  simulator.value = emptySimulator()
  overrideDrafts.value = {}
  draft.value = { id: '', courseName: '', credit: 1, scoreRaw: '' }
  simError.value = ''
}
function restoreOverride(id: string) {
  delete simulator.value.retakeOverrides[id]
  delete overrideDrafts.value[id]
  simError.value = ''
}
const gpa = ref<GpaSummary>(props.initialGpa)
let reqSeq = 0

const hasNewScores = computed(() => props.scores.some((s) => s.isNew))

const scoresStatus = computed(() =>
  props.moduleStatuses.find((s) => s.module === 'scores'),
)
const examsStatus = computed(() =>
  props.moduleStatuses.find((s) => s.module === 'exams'),
)

const termOptions = computed(() => {
  const set = new Set(props.scores.map((s) => s.termId).filter(Boolean))
  return ['all', ...Array.from(set).sort().reverse()]
})

watch(termOptions, (opts) => {
  if (!opts.includes(selectedTerm.value)) {
    selectedTerm.value = 'all'
  }
})

const filteredScores = computed(() =>
  selectedTerm.value === 'all'
    ? props.scores
    : props.scores.filter((s) => s.termId === selectedTerm.value),
)

const isScoresError = computed(() =>
  ['error', 'auth_expired', 'expired', 'degraded'].includes(scoresStatus.value?.status ?? ''),
)
const isExamsError = computed(() =>
  ['error', 'auth_expired', 'expired', 'degraded'].includes(examsStatus.value?.status ?? ''),
)

const gpaDisplay = computed(() =>
  gpa.value.courseCount > 0 && Number.isFinite(gpa.value.gpa)
    ? gpa.value.gpa.toFixed(3)
    : '--',
)
const avgScoreDisplay = computed(() =>
  gpa.value.courseCount > 0 && Number.isFinite(gpa.value.weightedAvgScore)
    ? gpa.value.weightedAvgScore.toFixed(2)
    : '--',
)
const totalCreditsDisplay = computed(() =>
  Number.isFinite(gpa.value.totalCredits)
    ? gpa.value.totalCredits.toFixed(1)
    : '0.0',
)

async function recalc() {
  const seq = ++reqSeq
  try {
    const tid = selectedTerm.value === 'all' ? null : selectedTerm.value
    const result = await api.calculateGpa(scale.value, excludedIds.value, tid)
    if (seq === reqSeq) {
      gpa.value = result
    }
  } catch (err) {
    if (seq === reqSeq) emit('toast', (err as Error).message)
  }
}

watch([scale, selectedTerm, () => props.scores], recalc, { deep: false })

function toggleExclude(id: string) {
  const idx = excludedIds.value.indexOf(id)
  if (idx >= 0) excludedIds.value.splice(idx, 1)
  else excludedIds.value.push(id)
  recalc()
}

async function markAllSeen() {
  try {
    await api.markScoresSeen()
    emit(
      'scoresUpdated',
      props.scores.map((s) => ({ ...s, isNew: false })),
    )
    emit('toast', '已清除新成绩提醒')
  } catch (err) {
    emit('toast', (err as Error).message)
  }
}

function daysUntil(dateStr: string): string {
  const [y, m, d] = dateStr.split('-').map(Number)
  const target = new Date(y, m - 1, d)
  const today = new Date()
  today.setHours(0, 0, 0, 0)
  const diff = Math.ceil((target.getTime() - today.getTime()) / 86400000)
  if (diff < 0) return '已结束'
  if (diff === 0) return '今天'
  return `剩 ${diff} 天`
}

async function handleExportIcs() {
  try {
    const ics = await api.exportExamsIcs()
    downloadOrShareIcs('ylxy-exams.ics', ics)
    emit('toast', '考试日历已交给下载或分享')
  } catch (err) {
    emit('toast', (err as Error).message)
  }
}

const scaleOptions: { value: GpaScale; label: string }[] = [
  { value: 'standard4', label: '标准 4.0' },
  { value: 'pku4', label: '北大 4.0' },
  { value: 'scale5', label: '5.0 制' },
]
</script>

<template>
  <div class="ui-page space-y-4">
    <!-- Sub Tabs -->
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="glass-panel inline-flex p-1 rounded-full">
        <button
          type="button"
          @click="subTab = 'scores'"
          class="px-4 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer tabular-nums"
          :class="
            subTab === 'scores'
              ? 'miku-btn-primary'
              : 'text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] hover:text-[var(--yy-text)] dark:hover:text-[var(--yy-text)]'
          "
        >
          成绩与 GPA ({{ scores.length }})
        </button>
        <button
          type="button"
          @click="subTab = 'exams'"
          class="px-4 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer tabular-nums"
          :class="
            subTab === 'exams'
              ? 'miku-btn-primary'
              : 'text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] hover:text-[var(--yy-text)] dark:hover:text-[var(--yy-text)]'
          "
        >
          考试安排 ({{ exams.length }})
        </button>
      </div>

      <button
        type="button"
        v-if="subTab === 'scores' && hasNewScores"
        @click="markAllSeen"
        class="px-3.5 py-1.5 rounded-full miku-badge-pink text-xs font-semibold cursor-pointer hover:brightness-95 transition"
      >
        新成绩标为已看
      </button>
      <button
        type="button"
        v-if="subTab === 'exams' && exams.length > 0"
        @click="handleExportIcs"
        class="px-3.5 py-1.5 rounded-full miku-btn-primary text-xs font-semibold cursor-pointer"
      >
        导出 .ics 日历
      </button>
    </div>

    <!-- Scores & GPA -->
    <template v-if="subTab === 'scores'">
      <div
        v-if="scoresStatus?.status === 'unsupported'"
        class="overflow-hidden glass-panel rounded-2xl p-3.5 text-xs text-[var(--yy-text)] dark:text-[var(--yy-text)] leading-relaxed flex items-start gap-2.5 border-l-[3px] border-l-[var(--yy-border)]"
      >
        <AppIcon name="shield" class-name="w-4 h-4 text-[var(--yy-warning)] dark:text-[var(--yy-warning)] shrink-0 mt-0.5" />
        <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">
          {{ scoresStatus?.errorMsg || '当前模式或接口暂未支持自动同步，已保留本地既有缓存。' }}
        </span>
      </div>

      <div
        v-else-if="isScoresError"
        class="overflow-hidden glass-panel rounded-2xl p-3.5 text-xs text-[var(--yy-text)] dark:text-[var(--yy-text)] leading-relaxed flex items-start gap-2.5 border-l-[3px] border-l-[var(--yy-border)]"
      >
        <AppIcon name="shield" class-name="w-4 h-4 text-[var(--yy-danger)] dark:text-[var(--yy-danger)] shrink-0 mt-0.5" />
        <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">
          <template v-if="scores.length > 0">
            成绩同步暂时失败（{{ scoresStatus?.errorMsg || '请检查校园网或认证状态' }}），已保留本地旧缓存。可在「设置」重新网页认证或点击重试。
          </template>
          <template v-else>
            成绩同步暂时失败（{{ scoresStatus?.errorMsg || '请检查校园网或认证状态' }}）。当前暂无本地成绩缓存，请前往「设置」重新网页认证后再试。
          </template>
        </span>
      </div>

      <!-- GPA Stage Hero Card -->
      <section class="relative overflow-hidden rounded-3xl miku-hero-deep miku-prism-sheen text-[var(--yy-text)] p-5">




        <div class="relative z-10 flex flex-wrap items-center justify-between gap-3">
          <div>
            <div class="flex items-center gap-2 text-xs text-[var(--yy-text-muted)]">

              <span>加权平均绩点（估算值，以教务处正式成绩单为准）</span>
            </div>
            <div class="text-4xl font-extrabold tracking-tight mt-1.5 tabular-nums text-[var(--yy-text)] drop-shadow-[0_2px_12px_rgba(122,242,232,0.28)]">
              {{ gpaDisplay }}
            </div>
          </div>
          <div class="flex gap-1.5 flex-wrap">
            <button
              type="button"
              v-for="opt in scaleOptions"
              :key="opt.value"
              @click="scale = opt.value"
              class="px-3 py-1 rounded-full text-xs font-medium transition cursor-pointer border"
              :class="
                scale === opt.value
                  ? 'bg-[var(--yy-primary)] text-[var(--yy-on-primary)] border-[var(--yy-border)] font-semibold shadow-xs'
                  : 'bg-[var(--yy-primary-soft)] text-[var(--yy-text)] border-[var(--yy-border)] hover:bg-[var(--yy-primary-soft)]'
              "
            >
              {{ opt.label }}
            </button>
          </div>
        </div>

        <div class="relative z-10 grid grid-cols-3 divide-x divide-white/14 mt-4 pt-3.5 border-t border-[var(--yy-border)] text-center">
          <div class="px-2">
            <div class="text-[11px] text-[var(--yy-text-muted)]">加权均分</div>
            <div class="text-base font-bold tabular-nums mt-0.5 text-[var(--yy-text)]">{{ avgScoreDisplay }}</div>
          </div>
          <div class="px-2">
            <div class="text-[11px] text-[var(--yy-text-muted)]">总学分</div>
            <div class="text-base font-bold tabular-nums mt-0.5 text-[var(--yy-text)]">{{ totalCreditsDisplay }}</div>
          </div>
          <div class="px-2">
            <div class="text-[11px] text-[var(--yy-text-muted)]">计入课程</div>
            <div class="text-base font-bold tabular-nums mt-0.5 text-[var(--yy-text)]">
              {{ gpa.courseCount }}
              <span v-if="gpa.excludedCount > 0" class="text-[10px] text-[var(--yy-danger)]">
                (-{{ gpa.excludedCount }})
              </span>
            </div>
          </div>
        </div>
      </section>

      <!-- Term Filter -->
      <div class="flex items-center gap-2 overflow-x-auto no-scrollbar pb-1">
        <button
          type="button"
          v-for="t in termOptions"
          :key="t"
          @click="selectedTerm = t"
          class="px-3.5 py-1 rounded-full text-xs font-medium whitespace-nowrap cursor-pointer transition"
          :class="
            selectedTerm === t
              ? 'miku-btn-primary'
              : 'glass-pill hover:border-[var(--yy-border)]'
          "
        >
          {{ t === 'all' ? '全部学期' : t }}
        </button>
      </div>

      <details class="glass-panel rounded-3xl p-4 min-w-0">
        <summary class="cursor-pointer font-semibold">GPA 模拟与目标反推</summary>
        <div class="mt-3 space-y-4 min-w-0">
          <p class="rounded-xl bg-[var(--yy-warning-soft)] p-3 text-sm font-semibold">仅本地模拟，不影响真实成绩</p>
          <p v-if="simulatorWarning" role="alert" class="text-sm text-[var(--yy-danger)]">{{ simulatorWarning }}</p>
          <p class="text-sm break-words">
            当前 GPA {{ currentSummary.courseCount ? currentSummary.gpa.toFixed(3) : '--' }}
            → 模拟 GPA {{ simTotals.summary.courseCount ? simTotals.summary.gpa.toFixed(3) : '--' }}
            （Δ {{ (simTotals.summary.gpa - currentSummary.gpa).toFixed(3) }}）
          </p>
          <p class="text-sm">模拟加权均分 {{ simTotals.summary.weightedAvgScore.toFixed(2) }} · 模拟总学分 {{ simTotals.summary.totalCredits.toFixed(2) }}</p>
          <button type="button" class="chip" @click="resetSimulator">重置全部模拟</button>
          <p v-if="simError" role="alert" class="text-sm text-[var(--yy-danger)]">{{ simError }}</p>

          <section class="space-y-2 min-w-0">
            <h3 class="font-semibold">预期新课</h3>
            <form class="grid gap-2 min-w-0 sm:grid-cols-3" @submit.prevent="savePlanned">
              <label class="min-w-0 text-sm">课程名
                <input v-model="draft.courseName" class="glass-input rounded-xl p-2 w-full min-w-0" required />
              </label>
              <label class="min-w-0 text-sm">学分
                <input v-model.number="draft.credit" type="number" min="0" max="30" step="any" class="glass-input rounded-xl p-2 w-full min-w-0" required />
              </label>
              <label class="min-w-0 text-sm">预期成绩
                <input v-model="draft.scoreRaw" placeholder="如 85 或 良好" class="glass-input rounded-xl p-2 w-full min-w-0" required />
              </label>
              <div class="flex flex-wrap gap-2">
                <button class="chip" type="submit">{{ draft.id ? '保存修改' : '添加课程' }}</button>
                <button v-if="draft.id" class="chip" type="button" @click="draft = { id: '', courseName: '', credit: 1, scoreRaw: '' }">取消编辑</button>
              </div>
            </form>
            <div v-for="p in simulator.planned" :key="p.id" class="flex flex-wrap items-center gap-2 text-sm min-w-0">
              <span class="min-w-0 break-words">{{ p.courseName }} · {{ p.credit }} 学分 · {{ p.scoreRaw }}</span>
              <button type="button" class="chip" @click="draft = { ...p }">编辑</button>
              <button type="button" class="chip" @click="simulator.planned = simulator.planned.filter(x => x.id !== p.id); if (draft.id === p.id) draft = { id: '', courseName: '', credit: 1, scoreRaw: '' }">删除</button>
            </div>
          </section>

          <section class="space-y-2 min-w-0">
            <h3 class="font-semibold">模拟重修与改分</h3>
            <p class="text-xs">跟随当前学期和课程勾选；已排除课程不计入模拟。</p>
            <div v-for="s in filteredScores.filter(x => !excludedIds.includes(x.id))" :key="s.id"
              class="flex flex-wrap items-center gap-2 min-w-0 text-sm">
              <label class="flex flex-wrap items-center gap-2 min-w-0">
                <span class="break-words">{{ s.courseName }}（原 {{ s.scoreRaw }}）</span>
                <input :value="overrideDrafts[s.id] ?? ''" @input="setOverride(s.id, $event)"
                  placeholder="模拟成绩" class="glass-input rounded-xl p-2 w-28 max-w-full min-w-0" />
              </label>
              <button v-if="overrideDrafts[s.id]" type="button" class="chip"
                @click="restoreOverride(s.id)">恢复原分</button>
            </div>
          </section>

          <section class="space-y-2 min-w-0">
            <h3 class="font-semibold">目标 GPA 反推</h3>
            <p class="text-xs">以当前模拟结果为基础，计算额外计划学分所需的平均绩点。</p>
            <div class="grid gap-2 min-w-0 sm:grid-cols-2">
              <label class="min-w-0 text-sm">目标 GPA
                <input v-model.number="targetGpa" type="number" min="0" :max="scale === 'scale5' ? 5 : 4" step="any" class="glass-input rounded-xl p-2 w-full min-w-0" />
              </label>
              <label class="min-w-0 text-sm">额外计划学分
                <input v-model.number="plannedCredits" type="number" min="0.01" step="any" class="glass-input rounded-xl p-2 w-full min-w-0" />
              </label>
            </div>
            <p role="status" class="text-sm break-words">
              {{ targetResult.status === 'invalid' ? '请输入有效目标和正数学分。'
                : targetResult.status === 'already_met' ? '已达到目标所需水平。'
                : targetResult.status === 'unreachable' ? '所需均绩超过制式上限。'
                : '所需平均绩点 ' + targetResult.required?.toFixed(3) }}
            </p>
          </section>
        </div>
      </details>

      <!-- Score List (native <label> for keyboard/SR accessibility, NO backdrop-filter on .glass-tile) -->
      <div v-if="filteredScores.length > 0" class="glass-panel rounded-3xl overflow-hidden">
        <label
          v-for="s in filteredScores"
          :key="s.id"
          class="list-row list-row-hover p-3.5 flex items-center justify-between gap-3 cursor-pointer"
          :class="excludedIds.includes(s.id) ? 'opacity-50' : ''"
        >
          <div class="flex items-center gap-3 min-w-0">
            <input
              type="checkbox"
              :checked="!excludedIds.includes(s.id)"
              @change="toggleExclude(s.id)"
              class="miku-check"
            />
            <div class="min-w-0">
              <div class="flex items-center gap-2">
                <span class="font-semibold text-sm truncate">{{ s.courseName }}</span>
                <span
                  v-if="s.isNew"
                  class="miku-chamfer px-2 py-0.5 miku-badge-pink text-[10px] font-bold shrink-0"
                >
                  NEW
                </span>
              </div>
              <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] mt-1">
                <span class="px-1.5 py-0.5 rounded-md bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)] tabular-nums">{{ s.termId }}</span>
                <span class="px-1.5 py-0.5 rounded-md bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)]">{{ s.courseType }}</span>
                <span class="tabular-nums">{{ s.credit }} 学分</span>
              </div>
            </div>
          </div>

          <div class="text-right shrink-0">
            <div class="text-lg font-extrabold text-[var(--yy-primary)] dark:text-[var(--yy-primary)] tabular-nums">
              {{ s.scoreRaw }}
            </div>
            <div class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] tabular-nums">
              绩点 {{ s.gpaPoint != null && Number.isFinite(s.gpaPoint) ? s.gpaPoint.toFixed(1) : '--' }}
            </div>
          </div>
        </label>
      </div>
      <div
        v-else
        class="glass-panel rounded-3xl py-14 px-6 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] flex flex-col items-center gap-3"
      >

        <p class="leading-relaxed max-w-xs">
          <template v-if="isScoresError">
            未能获取教务成绩，请前往「设置」重新完成网页认证后再次同步。
          </template>
          <template v-else-if="authMode === 'ylu_web'">
            当前教务系统暂无可显示的成绩记录，可点击下方按钮刷新同步。
          </template>
          <template v-else>
            暂无成绩数据，同步教务系统后将在这里显示
          </template>
        </p>
        <button
          type="button"
          :disabled="syncing"
          @click="emit('sync')"
          class="px-4 py-1.5 rounded-full miku-btn-primary text-xs font-semibold inline-flex items-center gap-1.5 cursor-pointer disabled:opacity-60 disabled:cursor-not-allowed"
        >
          <AppIcon name="refresh" class-name="w-3.5 h-3.5" />
          <span>{{ syncing ? '同步中...' : '重新同步' }}</span>
        </button>
      </div>
    </template>

    <!-- Exams -->
    <template v-else>
      <button v-if="!examForm" type="button" class="chip" @click="editExam()">新建本地考试</button>
      <form v-else class="glass-panel rounded-2xl p-3 grid gap-3 min-w-0 sm:grid-cols-2" @submit.prevent="saveExam">
        <label class="min-w-0 text-xs">课程名称
          <input v-model="examForm.courseName" required maxlength="200" class="glass-input w-full min-w-0 rounded-xl p-2" />
        </label>
        <label class="min-w-0 text-xs">考试日期
          <input v-model="examForm.examDate" type="date" required class="glass-input w-full min-w-0 rounded-xl p-2" />
        </label>
        <label class="min-w-0 text-xs">开始时间
          <input v-model="examForm.startTime" type="time" class="glass-input w-full min-w-0 rounded-xl p-2" />
        </label>
        <label class="min-w-0 text-xs">结束时间
          <input v-model="examForm.endTime" type="time" class="glass-input w-full min-w-0 rounded-xl p-2" />
        </label>
        <label class="min-w-0 text-xs">地点
          <input v-model="examForm.location" maxlength="1000" class="glass-input w-full min-w-0 rounded-xl p-2" />
        </label>
        <label class="min-w-0 text-xs">座位
          <input v-model="examForm.seatNo" maxlength="1000" class="glass-input w-full min-w-0 rounded-xl p-2" />
        </label>
        <label class="min-w-0 text-xs">备注
          <input v-model="examForm.note" maxlength="1000" class="glass-input w-full min-w-0 rounded-xl p-2" />
        </label>
        <div class="flex flex-wrap items-end gap-2">
          <button type="submit" class="chip" :disabled="examBusy">保存考试</button>
          <button type="button" class="chip" @click="examForm = null; deleteExamId = ''">取消</button>
        </div>
      </form>
      <div
        v-if="examsStatus?.status === 'unsupported'"
        class="overflow-hidden glass-panel rounded-2xl p-3.5 text-xs text-[var(--yy-text)] dark:text-[var(--yy-text)] leading-relaxed flex items-start gap-2.5 border-l-[3px] border-l-[var(--yy-border)]"
      >
        <AppIcon name="shield" class-name="w-4 h-4 text-[var(--yy-warning)] dark:text-[var(--yy-warning)] shrink-0 mt-0.5" />
        <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">
          {{ examsStatus?.errorMsg || '当前模式或接口暂未支持自动同步，已保留本地既有缓存。' }}
        </span>
      </div>

      <div
        v-else-if="isExamsError"
        class="overflow-hidden glass-panel rounded-2xl p-3.5 text-xs text-[var(--yy-text)] dark:text-[var(--yy-text)] leading-relaxed flex items-start gap-2.5 border-l-[3px] border-l-[var(--yy-border)]"
      >
        <AppIcon name="shield" class-name="w-4 h-4 text-[var(--yy-danger)] dark:text-[var(--yy-danger)] shrink-0 mt-0.5" />
        <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">
          <template v-if="exams.length > 0">
            考试安排同步暂时失败（{{ examsStatus?.errorMsg || '请检查校园网或认证状态' }}），已保留本地旧缓存。可在「设置」重新网页认证或点击重试。
          </template>
          <template v-else>
            考试安排同步暂时失败（{{ examsStatus?.errorMsg || '请检查校园网或认证状态' }}）。当前暂无本地缓存，请前往「设置」重新网页认证后再试。
          </template>
        </span>
      </div>

      <div v-if="exams.length > 0" class="grid gap-3 sm:grid-cols-2">
        <div
          v-for="ex in exams"
          :key="ex.id"
          class="glass-tile rounded-3xl p-4 flex flex-col justify-between gap-2.5 border-l-[3px] border-l-[var(--yy-border)]"
        >
          <div class="flex items-start justify-between gap-2">
            <div class="min-w-0">
              <div class="font-bold text-base truncate">{{ ex.courseName }}</div>
              <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] mt-1 tabular-nums">
                <span>{{ ex.examDate }}</span>
                <span class="px-1.5 py-0.5 rounded-md bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)]">
                  {{ ex.startTime && ex.endTime ? ex.startTime + ' - ' + ex.endTime : ex.startTime || ex.endTime || '全天' }}
                </span>
              </div>
            </div>
            <span
              class="miku-chamfer px-2.5 py-0.5 text-[11px] font-semibold shrink-0"
              :class="daysUntil(ex.examDate) === '已结束' ? 'glass-pill' : 'miku-badge-pink'"
            >
              {{ daysUntil(ex.examDate) }}
            </span>
          </div>
          <div class="flex items-center justify-between text-xs text-[var(--yy-text)] dark:text-[var(--yy-text)] pt-2.5 border-t border-[var(--yy-border)] dark:border-[var(--yy-border)]">
            <span v-if="ex.location" class="truncate">地点 {{ ex.location }}</span>
            <span v-if="ex.seatNo" class="font-semibold text-[var(--yy-primary)] dark:text-[var(--yy-primary)] tabular-nums shrink-0">
              座位 {{ ex.seatNo }}
            </span>
          </div>
          <div v-if="ex.note" class="text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">{{ ex.note }}</div>
          <div v-if="ex.id.startsWith('local:')" class="flex flex-wrap gap-2">
            <span class="chip">本地自建</span>
            <button type="button" class="chip" @click="editExam(ex)">编辑</button>
            <button type="button" class="chip" :disabled="examBusy" @click="deleteExam(ex.id)">
              {{ deleteExamId === ex.id ? '确认删除' : '删除' }}
            </button>
          </div>
        </div>
      </div>
      <div
        v-else
        class="glass-panel rounded-3xl py-14 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] flex flex-col items-center gap-2.5"
      >

        <span>当前暂无考试安排</span>
      </div>
    </template>
  </div>
</template>
