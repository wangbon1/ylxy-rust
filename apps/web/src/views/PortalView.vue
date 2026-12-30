<script setup lang="ts">
import { computed, ref } from 'vue'
import type { NotificationItem, TodoItem } from '../types'
import { api } from '../api/client'
import MikuDecor from '../components/MikuDecor.vue'

const props = defineProps<{
  notifications: NotificationItem[]
  todos: TodoItem[]
}>()

const emit = defineEmits<{
  (e: 'updateNotifications', items: NotificationItem[]): void
  (e: 'updateTodos', items: TodoItem[]): void
  (e: 'openNotice', notificationId: string): void
}>()

const mode = ref<'notices' | 'todos'>('notices')
const query = ref('')
const category = ref('全部')

const categories = computed(() => {
  const src = mode.value === 'notices' ? props.notifications : props.todos
  return ['全部', ...Array.from(new Set(src.map((i) => i.category)))]
})

const unreadCount = computed(() => props.notifications.filter((n) => !n.isRead).length)
const pendingTodoCount = computed(() => props.todos.filter((t) => !t.completed).length)

const filteredNotices = computed(() => {
  const q = query.value.trim().toLowerCase()
  return props.notifications.filter((n) => {
    const catOk = category.value === '全部' || n.category === category.value
    const qOk =
      !q ||
      n.title.toLowerCase().includes(q) ||
      n.summary.toLowerCase().includes(q) ||
      n.source.toLowerCase().includes(q)
    return catOk && qOk
  })
})

const filteredTodos = computed(() => {
  const q = query.value.trim().toLowerCase()
  return props.todos.filter((t) => {
    const catOk = category.value === '全部' || t.category === category.value
    const qOk = !q || t.title.toLowerCase().includes(q) || t.source.toLowerCase().includes(q)
    return catOk && qOk
  })
})

async function clickNotice(n: NotificationItem) {
  if (!n.isRead) {
    await api.markNotificationRead(n.id, true)
    emit(
      'updateNotifications',
      props.notifications.map((x) => (x.id === n.id ? { ...x, isRead: true } : x)),
    )
  }
  emit('openNotice', n.id)
}

async function toggleTodo(t: TodoItem) {
  const next = !t.completed
  await api.toggleTodo(t.id, next)
  emit(
    'updateTodos',
    props.todos.map((x) => (x.id === t.id ? { ...x, completed: next } : x)),
  )
}
</script>

<template>
  <div class="space-y-4">
    <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
      <div class="glass-panel inline-flex p-1 rounded-full self-start">
        <button
          type="button"
          @click="mode = 'notices'; category = '全部'"
          class="px-4 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer flex items-center gap-1.5"
          :class="
            mode === 'notices'
              ? 'miku-btn-primary'
              : 'text-[#3B5B64] dark:text-[#9CC7CC] hover:text-[#11252C] dark:hover:text-[#EAFBF9]'
          "
        >
          <span>统一通知</span>
          <span
            v-if="unreadCount > 0"
            class="miku-chamfer px-1.5 py-0.5 text-[10px] leading-none font-bold tabular-nums"
            :class="mode === 'notices' ? 'bg-[#B5165B] text-white' : 'miku-badge-pink'"
          >
            {{ unreadCount }}
          </span>
        </button>
        <button
          type="button"
          @click="mode = 'todos'; category = '全部'"
          class="px-4 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer flex items-center gap-1.5"
          :class="
            mode === 'todos'
              ? 'miku-btn-primary'
              : 'text-[#3B5B64] dark:text-[#9CC7CC] hover:text-[#11252C] dark:hover:text-[#EAFBF9]'
          "
        >
          <span>待办聚合</span>
          <span
            v-if="pendingTodoCount > 0"
            class="miku-chamfer px-1.5 py-0.5 text-[10px] leading-none font-bold tabular-nums"
            :class="mode === 'todos' ? 'bg-[#062B32]/65 text-white' : 'miku-badge-teal'"
          >
            {{ pendingTodoCount }}
          </span>
        </button>
      </div>

      <input
        v-model="query"
        type="search"
        placeholder="搜索标题、来源或关键词..."
        class="glass-input w-full sm:w-64 px-4 py-2 rounded-full text-xs"
      />
    </div>

    <div class="flex items-center gap-2 overflow-x-auto no-scrollbar pb-1">
      <button
        type="button"
        v-for="cat in categories"
        :key="cat"
        @click="category = cat"
        class="px-3.5 py-1 rounded-full text-xs font-medium whitespace-nowrap cursor-pointer transition"
        :class="category === cat ? 'miku-btn-primary' : 'glass-pill hover:border-[#39C5BB]/45'"
      >
        {{ cat }}
      </button>
    </div>

    <div v-if="mode === 'notices'" class="space-y-2.5">
      <button
        type="button"
        v-for="n in filteredNotices"
        :key="n.id"
        @click="clickNotice(n)"
        class="w-full text-left glass-tile rounded-3xl p-4 cursor-pointer"
        :class="!n.isRead ? 'border-l-[3px] border-l-[#E12885]' : ''"
      >
        <div class="flex items-start gap-3">
          <span
            class="mt-1.5 w-2 h-2 rounded-full shrink-0"
            :class="
              n.isRead
                ? 'bg-[#39C5BB]/28 dark:bg-[#7AF2E8]/22'
                : 'bg-[#E12885] shadow-[0_0_8px_rgba(225,40,133,0.75)]'
            "
          />
          <div class="min-w-0 flex-1">
            <div
              class="font-semibold text-sm leading-snug"
              :class="n.isRead ? 'text-[#3B5B64] dark:text-[#9CC7CC]' : ''"
            >
              {{ n.title }}
            </div>
            <p class="text-xs text-[#3B5B64] dark:text-[#9CC7CC] mt-1 line-clamp-2">{{ n.summary }}</p>
            <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-[#3B5B64] dark:text-[#9CC7CC] mt-2.5">
              <span class="miku-chamfer px-2 py-0.5 miku-badge-teal font-semibold">{{ n.source }}</span>
              <span class="px-2 py-0.5 rounded-full bg-white/65 dark:bg-white/8">{{ n.category }}</span>
              <span class="ml-auto tabular-nums">{{ n.publishedAt }}</span>
            </div>
          </div>
        </div>
      </button>
      <div
        v-if="filteredNotices.length === 0"
        class="glass-panel rounded-3xl py-14 text-center text-xs text-[#3B5B64] dark:text-[#9CC7CC] flex flex-col items-center gap-2.5"
      >
        <MikuDecor variant="ribbon-bow" tone="teal" class-name="w-14 h-8 opacity-55" />
        <span>没有找到符合条件的通知</span>
      </div>
    </div>

    <div v-else class="space-y-2.5">
      <label
        v-for="t in filteredTodos"
        :key="t.id"
        class="glass-tile rounded-3xl p-4 flex items-center gap-3 cursor-pointer"
        :class="!t.completed ? 'border-l-[3px] border-l-[#39C5BB]' : ''"
      >
        <input
          type="checkbox"
          :checked="t.completed"
          @change="toggleTodo(t)"
          class="w-4 h-4 accent-[#0A6363] dark:accent-[#7AF2E8] rounded shrink-0"
        />
        <div class="min-w-0 flex-1">
          <div class="font-semibold text-sm" :class="t.completed ? 'line-through text-[#3B5B64]/75 dark:text-[#9CC7CC]/65' : ''">
            {{ t.title }}
          </div>
          <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-[#3B5B64] dark:text-[#9CC7CC] mt-1.5">
            <span class="miku-chamfer px-2 py-0.5 miku-badge-teal font-semibold">{{ t.source }}</span>
            <span class="px-2 py-0.5 rounded-full bg-white/65 dark:bg-white/8">{{ t.category }}</span>
            <span v-if="t.dueAt" class="miku-chamfer px-2 py-0.5 miku-badge-pink font-semibold tabular-nums">
              截止 {{ t.dueAt }}
            </span>
          </div>
        </div>
      </label>
      <div
        v-if="filteredTodos.length === 0"
        class="glass-panel rounded-3xl py-14 text-center text-xs text-[#3B5B64] dark:text-[#9CC7CC] flex flex-col items-center gap-2.5"
      >
        <MikuDecor variant="ribbon-bow" tone="teal" class-name="w-14 h-8 opacity-55" />
        <span>没有找到符合条件的待办事项</span>
      </div>
    </div>
  </div>
</template>
