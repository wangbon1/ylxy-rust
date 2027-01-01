<script setup lang="ts">
import { computed, ref } from 'vue'
import type { NotificationItem, TodoItem } from '../types'
import { api } from '../api/client'

const props = defineProps<{
  notifications: NotificationItem[]
  todos: TodoItem[]
}>()

const emit = defineEmits<{
  (e: 'updateNotifications', items: NotificationItem[]): void
  (e: 'updateTodos', items: TodoItem[]): void
  (e: 'openNotice', notificationId: string): void
  (e: 'toast', message: string, kind: 'error'): void
}>()

const mode = defineModel<'notices' | 'todos'>('mode', { default: 'notices' })
const pending = ref<string[]>([])
const query = ref('')
const category = ref('全部')
const todoForm = ref<{ id?: string; title: string; category: string; dueAt: string }>({
  title: '', category: '个人', dueAt: '',
})
const todoFormOpen = ref(false)
const todoBusy = ref(false)
const deleteTodoId = ref('')

function editTodo(todo?: TodoItem) {
  deleteTodoId.value = ''
  todoForm.value = todo
    ? { id: todo.id, title: todo.title, category: todo.category, dueAt: /^\d{4}-\d{2}-\d{2}$/.test(todo.dueAt ?? '') ? todo.dueAt + 'T09:00' : (todo.dueAt ?? '') }
    : { title: '', category: '个人', dueAt: '' }
  todoFormOpen.value = true
}

async function saveTodo() {
  if (todoBusy.value) return
  todoBusy.value = true
  try {
    const form = todoForm.value
    const items = await api.saveLocalTodo({ ...form, dueAt: form.dueAt || null })
    emit('updateTodos', items)
    api.refreshWidget()
    todoFormOpen.value = false
    category.value = '全部'
    query.value = ''
  } catch (err) {
    emit('toast', '保存待办失败：' + String(err), 'error')
  } finally {
    todoBusy.value = false
  }
}

async function deleteTodo(id: string) {
  if (todoBusy.value) return
  if (deleteTodoId.value !== id) { deleteTodoId.value = id; return }
  todoBusy.value = true
  try {
    emit('updateTodos', await api.deleteLocalTodo(id))
    api.refreshWidget()
    deleteTodoId.value = ''
    if (todoForm.value.id === id) todoFormOpen.value = false
  } catch (err) {
    emit('toast', '删除待办失败：' + String(err), 'error')
  } finally {
    todoBusy.value = false
  }
}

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
  const key = 'notice:' + n.id
  if (pending.value.includes(key)) return
  pending.value.push(key)
  try {
    if (!n.isRead) {
      await api.markNotificationRead(n.id, true)
      emit('updateNotifications', props.notifications.map((x) => (x.id === n.id ? { ...x, isRead: true } : x)))
    }
    emit('openNotice', n.id)
  } catch {
    emit('toast', '标记通知失败，请重试。', 'error')
  } finally {
    pending.value = pending.value.filter((id) => id !== key)
  }
}

async function toggleTodo(t: TodoItem, event: Event) {
  const input = event.target as HTMLInputElement
  const key = 'todo:' + t.id
  if (pending.value.includes(key)) {
    input.checked = t.completed
    return
  }
  pending.value.push(key)
  const next = !t.completed
  try {
    await api.toggleTodo(t.id, next)
    api.refreshWidget()
    emit('updateTodos', props.todos.map((x) => (x.id === t.id ? { ...x, completed: next } : x)))
  } catch {
    input.checked = t.completed
    emit('toast', '更新待办失败，请重试。', 'error')
  } finally {
    pending.value = pending.value.filter((id) => id !== key)
  }
}
</script>

<template>
  <div class="ui-page space-y-4">
    <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
      <div class="seg self-start">
        <button
          type="button"
          @click="mode = 'notices'; category = '全部'" :aria-pressed="mode === 'notices'"
          class="seg-item"
          :class="
            mode === 'notices'
              ? 'text-[var(--yy-primary)] dark:text-[var(--yy-primary)]'
              : 'text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] hover:text-[var(--yy-text)] dark:hover:text-[var(--yy-text)]'
          "
        >
          <span>统一通知</span>
          <span
            v-if="unreadCount > 0"
            class="miku-chamfer px-1.5 py-0.5 text-[10px] leading-none font-bold tabular-nums"
            :class="mode === 'notices' ? 'bg-[var(--yy-danger-soft)] text-[var(--yy-text)]' : 'miku-badge-pink'"
          >
            {{ unreadCount }}
          </span>
        </button>
        <button
          type="button"
          @click="mode = 'todos'; category = '全部'" :aria-pressed="mode === 'todos'"
          class="seg-item"
          :class="
            mode === 'todos'
              ? 'text-[var(--yy-primary)] dark:text-[var(--yy-primary)]'
              : 'text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] hover:text-[var(--yy-text)] dark:hover:text-[var(--yy-text)]'
          "
        >
          <span>待办聚合</span>
          <span
            v-if="pendingTodoCount > 0"
            class="miku-chamfer px-1.5 py-0.5 text-[10px] leading-none font-bold tabular-nums"
            :class="mode === 'todos' ? 'bg-[var(--yy-primary-soft)] text-[var(--yy-text)]' : 'miku-badge-teal'"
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
        class="chip" :aria-pressed="category === cat"
      >
        {{ cat }}
      </button>
    </div>

    <div v-if="mode === 'notices'" :class="filteredNotices.length ? 'glass-panel rounded-3xl overflow-hidden' : ''">
      <button
        type="button"
        v-for="n in filteredNotices"
        :disabled="pending.includes('notice:' + n.id)"
        :key="n.id"
        @click="clickNotice(n)"
        class="w-full text-left list-row list-row-hover p-4 cursor-pointer"
        :class="!n.isRead ? 'border-l-[3px] border-l-[var(--yy-border)]' : ''"
      >
        <div class="flex items-start gap-3">
          <span
            class="mt-1.5 w-2 h-2 rounded-full shrink-0"
            :class="
              n.isRead
                ? 'bg-[var(--yy-primary-soft)] dark:bg-[var(--yy-primary-soft)]'
                : 'bg-[var(--yy-danger-soft)] shadow-[0_0_8px_rgba(225,40,133,0.75)]'
            "
          />
          <div class="min-w-0 flex-1">
            <div
              class="font-semibold text-sm leading-snug"
              :class="n.isRead ? 'text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]' : ''"
            >
              {{ n.title }}
            </div>
            <p class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] mt-1 line-clamp-2">{{ n.summary }}</p>
            <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] mt-2.5">
              <span class="miku-chamfer px-2 py-0.5 miku-badge-teal font-semibold">{{ n.source }}</span>
              <span class="px-2 py-0.5 rounded-full bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)]">{{ n.category }}</span>
              <span class="ml-auto tabular-nums">{{ n.publishedAt }}</span>
            </div>
          </div>
        </div>
      </button>
      <div
        v-if="filteredNotices.length === 0"
        class="glass-panel rounded-3xl py-14 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] flex flex-col items-center gap-2.5"
      >

        <span>没有找到符合条件的通知</span>
      </div>
    </div>

    <div v-if="mode === 'todos'" class="space-y-3 min-w-0">
      <button v-if="!todoFormOpen" type="button" class="chip" @click="editTodo()">新建本地待办</button>
      <form v-else class="glass-panel rounded-2xl p-3 grid gap-3 min-w-0" @submit.prevent="saveTodo">
        <label class="min-w-0 text-xs">待办名称
          <input v-model="todoForm.title" required maxlength="200" class="glass-input w-full min-w-0 rounded-xl p-2" />
        </label>
        <label class="min-w-0 text-xs">分类
          <input v-model="todoForm.category" required maxlength="200" class="glass-input w-full min-w-0 rounded-xl p-2" />
        </label>
        <label class="min-w-0 text-xs">截止时间（可选）
          <input v-model="todoForm.dueAt" type="datetime-local" class="glass-input w-full min-w-0 rounded-xl p-2" />
        </label>
        <div class="flex flex-wrap gap-2">
          <button type="submit" class="chip" :disabled="todoBusy">保存待办</button>
          <button type="button" class="chip" @click="todoFormOpen = false; deleteTodoId = ''">取消</button>
        </div>
      </form>
    <div :class="filteredTodos.length ? 'glass-panel rounded-3xl overflow-hidden' : ''">
      <div
        v-for="t in filteredTodos"
        :key="t.id"
        class="list-row list-row-hover p-4 flex flex-wrap items-center gap-3"
        :class="!t.completed ? 'border-l-[3px] border-l-[var(--yy-border)]' : ''"
      >
        <input
          type="checkbox"
          :aria-label="'完成 ' + t.title"
          :checked="t.completed"
          :disabled="pending.includes('todo:' + t.id)"
          @change="toggleTodo(t, $event)"
          class="miku-check"
        />
        <div class="min-w-0 flex-1">
          <div class="font-semibold text-sm" :class="t.completed ? 'line-through text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]' : ''">
            {{ t.title }}
          </div>
          <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] mt-1.5">
            <span class="miku-chamfer px-2 py-0.5 miku-badge-teal font-semibold">{{ t.source }}</span>
            <span class="px-2 py-0.5 rounded-full bg-[var(--yy-surface-alt)] dark:bg-[var(--yy-surface-alt)]">{{ t.category }}</span>
            <span v-if="t.dueAt" class="miku-chamfer px-2 py-0.5 miku-badge-pink font-semibold tabular-nums">
              截止 {{ t.dueAt }}
            </span>
          </div>
        </div>
        <div v-if="t.id.startsWith('local:')" class="flex flex-wrap gap-1 shrink-0">
          <button type="button" class="chip" @click="editTodo(t)">编辑</button>
          <button type="button" class="chip" :disabled="todoBusy" @click="deleteTodo(t.id)">
            {{ deleteTodoId === t.id ? '确认删除' : '删除' }}
          </button>
        </div>
      </div>
      <div
        v-if="filteredTodos.length === 0"
        class="glass-panel rounded-3xl py-14 text-center text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)] flex flex-col items-center gap-2.5"
      >

        <span>没有找到符合条件的待办事项</span>
      </div>
    </div>
    </div>
  </div>
</template>
