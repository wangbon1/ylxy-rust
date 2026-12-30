<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { Exam, GpaScale, GpaSummary, ModuleSyncStatus, ProviderMode, Score } from '../types'
import { api } from '../api/client'
import MikuIcons from '../components/MikuIcons.vue'
import MikuDecor from '../components/MikuDecor.vue'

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
  (e: 'sync'): void
}>()

const subTab = ref<'scores' | 'exams'>('scores')
const scale = ref<GpaScale>(props.initialGpa.scale || 'standard4')
const selectedTerm = ref<string>('all')
const excludedIds = ref<string[]>([])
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
    const blob = new Blob([ics], { type: 'text/calendar;charset=utf-8' })
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = 'ylxy-exams.ics'
    a.click()
    URL.revokeObjectURL(url)
    emit('toast', '已导出考试日历 ylxy-exams.ics')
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
  <div class="space-y-4">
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
              : 'text-[#3B5B64] dark:text-[#9CC7CC] hover:text-[#11252C] dark:hover:text-[#EAFBF9]'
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
              : 'text-[#3B5B64] dark:text-[#9CC7CC] hover:text-[#11252C] dark:hover:text-[#EAFBF9]'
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
        class="overflow-hidden glass-panel rounded-2xl p-3.5 text-xs text-[#11252C] dark:text-[#EAFBF9] leading-relaxed flex items-start gap-2.5 border-l-[3px] border-l-[#F59E0B]"
      >
        <MikuIcons name="shield" class-name="w-4 h-4 text-[#B45309] dark:text-[#FCD34D] shrink-0 mt-0.5" />
        <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">
          成绩同步暂未适配教务系统（<span class="font-mono">jwxt.yulinu.edu.cn</span>），当前已保留本地既有缓存，不会被同步覆盖。
        </span>
      </div>

      <div
        v-else-if="isScoresError"
        class="overflow-hidden glass-panel rounded-2xl p-3.5 text-xs text-[#11252C] dark:text-[#EAFBF9] leading-relaxed flex items-start gap-2.5 border-l-[3px] border-l-[#E12885]"
      >
        <MikuIcons name="shield" class-name="w-4 h-4 text-[#A61458] dark:text-[#FF99C8] shrink-0 mt-0.5" />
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
      <section class="relative overflow-hidden rounded-3xl miku-hero-deep miku-prism-sheen text-white p-5">
        <MikuDecor
          variant="diagonal-prism"
          tone="dark"
          class-name="absolute inset-y-0 right-0 w-72 h-full opacity-35"
        />
        <MikuDecor
          variant="staff-arc"
          tone="dark"
          class-name="absolute right-0 bottom-0 w-64 h-24 opacity-40"
        />
        <MikuDecor
          variant="diamond-sparkle"
          tone="dark"
          class-name="absolute right-4 top-3 w-10 h-10 opacity-45"
        />

        <div class="relative z-10 flex flex-wrap items-center justify-between gap-3">
          <div>
            <div class="flex items-center gap-2 text-xs text-[#D5FAF6]">
              <MikuDecor variant="mini-eq" tone="dark" class-name="w-3.5 h-3" />
              <span>加权平均绩点（估算值，以教务处正式成绩单为准）</span>
            </div>
            <div class="text-4xl font-extrabold tracking-tight mt-1.5 tabular-nums text-white drop-shadow-[0_2px_12px_rgba(122,242,232,0.28)]">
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
                  ? 'bg-[#7AF2E8] text-[#072026] border-[#7AF2E8] font-semibold shadow-xs'
                  : 'bg-[#071D26]/65 text-[#EAFBF9] border-white/25 hover:bg-[#0B2B38]/85'
              "
            >
              {{ opt.label }}
            </button>
          </div>
        </div>

        <div class="relative z-10 grid grid-cols-3 divide-x divide-white/14 mt-4 pt-3.5 border-t border-white/16 text-center">
          <div class="px-2">
            <div class="text-[11px] text-[#C7F7F3]/85">加权均分</div>
            <div class="text-base font-bold tabular-nums mt-0.5 text-white">{{ avgScoreDisplay }}</div>
          </div>
          <div class="px-2">
            <div class="text-[11px] text-[#C7F7F3]/85">总学分</div>
            <div class="text-base font-bold tabular-nums mt-0.5 text-white">{{ totalCreditsDisplay }}</div>
          </div>
          <div class="px-2">
            <div class="text-[11px] text-[#C7F7F3]/85">计入课程</div>
            <div class="text-base font-bold tabular-nums mt-0.5 text-white">
              {{ gpa.courseCount }}
              <span v-if="gpa.excludedCount > 0" class="text-[10px] text-[#FF99C8]">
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
              : 'glass-pill hover:border-[#39C5BB]/45'
          "
        >
          {{ t === 'all' ? '全部学期' : t }}
        </button>
      </div>

      <!-- Score List (native <label> for keyboard/SR accessibility, NO backdrop-filter on .glass-tile) -->
      <div v-if="filteredScores.length > 0" class="space-y-2.5">
        <label
          v-for="s in filteredScores"
          :key="s.id"
          class="glass-tile rounded-2xl p-3.5 flex items-center justify-between gap-3 cursor-pointer"
          :class="excludedIds.includes(s.id) ? 'opacity-50' : ''"
        >
          <div class="flex items-center gap-3 min-w-0">
            <input
              type="checkbox"
              :checked="!excludedIds.includes(s.id)"
              @change="toggleExclude(s.id)"
              class="w-4 h-4 accent-[#0A6363] dark:accent-[#7AF2E8] rounded shrink-0"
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
              <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-[#3B5B64] dark:text-[#9CC7CC] mt-1">
                <span class="px-1.5 py-0.5 rounded-md bg-white/65 dark:bg-white/8 tabular-nums">{{ s.termId }}</span>
                <span class="px-1.5 py-0.5 rounded-md bg-white/65 dark:bg-white/8">{{ s.courseType }}</span>
                <span class="tabular-nums">{{ s.credit }} 学分</span>
              </div>
            </div>
          </div>

          <div class="text-right shrink-0">
            <div class="text-lg font-extrabold text-[#0A6363] dark:text-[#7AF2E8] tabular-nums">
              {{ s.scoreRaw }}
            </div>
            <div class="text-[11px] text-[#3B5B64] dark:text-[#9CC7CC] tabular-nums">
              绩点 {{ s.gpaPoint != null && Number.isFinite(s.gpaPoint) ? s.gpaPoint.toFixed(1) : '--' }}
            </div>
          </div>
        </label>
      </div>
      <div
        v-else
        class="glass-panel rounded-3xl py-14 px-6 text-center text-xs text-[#3B5B64] dark:text-[#9CC7CC] flex flex-col items-center gap-3"
      >
        <MikuDecor variant="ribbon-bow" tone="teal" class-name="w-14 h-8 opacity-55" />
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
          <MikuIcons name="refresh" class-name="w-3.5 h-3.5" />
          <span>{{ syncing ? '同步中...' : '重新同步' }}</span>
        </button>
      </div>
    </template>

    <!-- Exams -->
    <template v-else>
      <div
        v-if="examsStatus?.status === 'unsupported'"
        class="overflow-hidden glass-panel rounded-2xl p-3.5 text-xs text-[#11252C] dark:text-[#EAFBF9] leading-relaxed flex items-start gap-2.5 border-l-[3px] border-l-[#F59E0B]"
      >
        <MikuIcons name="shield" class-name="w-4 h-4 text-[#B45309] dark:text-[#FCD34D] shrink-0 mt-0.5" />
        <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">
          考试安排同步暂未适配教务系统（<span class="font-mono">jwxt.yulinu.edu.cn</span>），当前已保留本地既有缓存，不会被同步覆盖。
        </span>
      </div>

      <div
        v-else-if="isExamsError"
        class="overflow-hidden glass-panel rounded-2xl p-3.5 text-xs text-[#11252C] dark:text-[#EAFBF9] leading-relaxed flex items-start gap-2.5 border-l-[3px] border-l-[#E12885]"
      >
        <MikuIcons name="shield" class-name="w-4 h-4 text-[#A61458] dark:text-[#FF99C8] shrink-0 mt-0.5" />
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
          class="glass-tile rounded-3xl p-4 flex flex-col justify-between gap-2.5 border-l-[3px] border-l-[#39C5BB]"
        >
          <div class="flex items-start justify-between gap-2">
            <div class="min-w-0">
              <div class="font-bold text-base truncate">{{ ex.courseName }}</div>
              <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-[#3B5B64] dark:text-[#9CC7CC] mt-1 tabular-nums">
                <span>{{ ex.examDate }}</span>
                <span class="px-1.5 py-0.5 rounded-md bg-white/65 dark:bg-white/8">
                  {{ ex.startTime }} - {{ ex.endTime }}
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
          <div class="flex items-center justify-between text-xs text-[#11252C] dark:text-[#EAFBF9] pt-2.5 border-t border-[#39C5BB]/18 dark:border-[#7AF2E8]/14">
            <span class="truncate">地点 {{ ex.location }}</span>
            <span v-if="ex.seatNo" class="font-semibold text-[#0A6363] dark:text-[#7AF2E8] tabular-nums shrink-0">
              座位 {{ ex.seatNo }}
            </span>
          </div>
          <div v-if="ex.note" class="text-[11px] text-[#3B5B64] dark:text-[#9CC7CC]">{{ ex.note }}</div>
        </div>
      </div>
      <div
        v-else
        class="glass-panel rounded-3xl py-14 text-center text-xs text-[#3B5B64] dark:text-[#9CC7CC] flex flex-col items-center gap-2.5"
      >
        <MikuDecor variant="ribbon-bow" tone="teal" class-name="w-14 h-8 opacity-55" />
        <span>当前暂无考试安排</span>
      </div>
    </template>
  </div>
</template>
