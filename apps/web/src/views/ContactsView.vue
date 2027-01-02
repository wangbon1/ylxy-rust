<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import type { CampusContactItem } from '../types'
import { api } from '../api/client'
import { ContactsConflictError, readContacts, searchContacts, writeContacts, type Contact } from '../contactsStore'

type ContactsMode = 'public' | 'local'

const mode = ref<ContactsMode>('public')
const publicContacts = ref<CampusContactItem[]>([])
const publicSource = ref('')
const publicSourceUrl = ref('')
const publicLoading = ref(false)
const publicError = ref('')
const copiedKey = ref('')
let copiedTimer: number | undefined
let publicReqSeq = 0

let storedRaw: string | null = null
const contacts = ref<Contact[]>([])
const query = ref('')
const editing = ref<string | null>(null)
const formOpen = ref(false)
const confirmDelete = ref<string | null>(null)
const error = ref('')
const storageAvailable = ref(true)
const emptyForm = (): Contact => ({ id: '', name: '', department: '', phone: '', email: '' })
const form = ref<Contact>(emptyForm())

function formatErr(err: unknown): string {
  if (err instanceof Error && err.message) return err.message
  if (typeof err === 'object' && err !== null && 'message' in err) {
    const m = (err as { message?: unknown }).message
    if (typeof m === 'string' && m.trim()) return m
  }
  return String(err)
}

async function loadPublicDirectory() {
  const seq = ++publicReqSeq
  publicLoading.value = true
  publicError.value = ''
  try {
    const res = await api.fetchCampusDirectory()
    if (seq === publicReqSeq) {
      publicContacts.value = res.items
      publicSource.value = res.source
      publicSourceUrl.value = res.sourceUrl
    }
  } catch (err) {
    if (seq === publicReqSeq) {
      publicError.value = formatErr(err)
    }
  } finally {
    if (seq === publicReqSeq) {
      publicLoading.value = false
    }
  }
}

async function copyPhone(id: string, phone: string) {
  const value = phone.trim()
  if (!value) return
  try {
    await navigator.clipboard.writeText(value)
    copiedKey.value = id
    window.clearTimeout(copiedTimer)
    copiedTimer = window.setTimeout(() => {
      if (copiedKey.value === id) copiedKey.value = ''
    }, 1800)
  } catch {
    copiedKey.value = `err:${id}`
    window.clearTimeout(copiedTimer)
    copiedTimer = window.setTimeout(() => {
      if (copiedKey.value === `err:${id}`) copiedKey.value = ''
    }, 2200)
  }
}

const publicSourceCaption = computed(() => {
  switch (publicSource.value) {
    case 'dzbgs_public':
      return '党政办公开黄页 · 实时同步（仅部门座机）'
    case 'dzbgs_cached':
      return '党政办公开黄页 · 本地缓存（当前网络受校内访问限制，已自动回退）'
    case 'dzbgs_builtin_snapshot':
      return '党政办公开黄页 · 内置离线黄页（当前网络/代理受校内 IP 限制，已自动加载）'
    case 'mock':
      return '演示数据 · 校方部门办公电话'
    default:
      return '党政办公开黄页 · 仅部门座机'
  }
})

const publicSourceBadge = computed(() => {
  switch (publicSource.value) {
    case 'dzbgs_public':
      return '校方实时'
    case 'dzbgs_cached':
      return '本地缓存'
    case 'dzbgs_builtin_snapshot':
      return '内置离线'
    case 'mock':
      return '演示数据'
    default:
      return '校方公开页'
  }
})

const filteredPublic = computed(() => {
  const q = query.value.trim().toLocaleLowerCase()
  return publicContacts.value.filter((item) =>
    !q || [item.name, item.department, item.phone, item.email].some((v) => v.toLocaleLowerCase().includes(q)),
  )
})

onMounted(() => {
  loadPublicDirectory()
})

onBeforeUnmount(() => {
  window.clearTimeout(copiedTimer)
})

function reloadContacts() {
  try {
    const result = readContacts(localStorage)
    contacts.value = result.contacts
    storedRaw = result.raw
    storageAvailable.value = true
    error.value = ''
    formOpen.value = false
    confirmDelete.value = null
  } catch {
    storageAvailable.value = false
    error.value = '无法读取本地通讯录。为保护原数据，已暂停写入。'
  }
}
reloadContacts()

const filtered = computed(() => searchContacts(contacts.value, query.value))

function persist(next: Contact[]): boolean {
  if (!storageAvailable.value) return false
  try {
    storedRaw = writeContacts(localStorage, next, storedRaw)
    contacts.value = next
    error.value = ''
    return true
  } catch (err) {
    if (err instanceof ContactsConflictError) {
      storageAvailable.value = false
      error.value = '通讯录已在其他位置变更。请重新读取后再编辑。'
    } else {
      error.value = '保存失败，请检查设备存储空间或应用存储权限。'
    }
    return false
  }
}

function openForm(contact?: Contact) {
  error.value = ''
  editing.value = contact?.id ?? null
  form.value = contact ? { ...contact } : emptyForm()
  formOpen.value = true
  confirmDelete.value = null
}

function save() {
  const c = { ...form.value, name: form.value.name.trim(), department: form.value.department.trim(),
    phone: form.value.phone.trim(), email: form.value.email.trim() }
  if (!c.name) {
    error.value = '请填写姓名。'
    return
  }
  if (!c.id) c.id = typeof globalThis.crypto?.randomUUID === 'function'
    ? globalThis.crypto.randomUUID() : Date.now().toString(36) + Math.random().toString(36).slice(2)
  const next = editing.value
    ? contacts.value.map((item) => item.id === editing.value ? c : item)
    : [...contacts.value, c]
  if (persist(next)) formOpen.value = false
}

function remove(id: string) {
  if (persist(contacts.value.filter((c) => c.id !== id))) confirmDelete.value = null
}
</script>

<template>
  <section class="ui-page space-y-4 max-w-3xl">
    <div class="glass-panel rounded-3xl p-4 sm:p-5 space-y-3">
      <div class="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 class="text-lg font-bold">校园通讯录</h2>
          <p class="text-xs mt-1 text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
            可查询校方公开部门办公电话，或管理仅保存在此设备的本地联系人。
          </p>
        </div>
        <button
          v-if="mode === 'local'"
          type="button"
          class="miku-btn-primary rounded-full px-4 py-2 text-sm font-semibold shrink-0 cursor-pointer"
          :disabled="!storageAvailable"
          @click="openForm()"
        >
          添加联系人
        </button>
        <button
          v-else
          type="button"
          class="miku-btn-primary rounded-full px-4 py-2 text-xs font-semibold shrink-0 cursor-pointer disabled:opacity-60"
          :disabled="publicLoading"
          @click="loadPublicDirectory"
        >
          {{ publicLoading ? '刷新中…' : '刷新黄页' }}
        </button>
      </div>

      <div class="seg" role="tablist" aria-label="通讯录分类">
        <button
          type="button"
          role="tab"
          :aria-selected="mode === 'public'"
          class="seg-item"
          @click="mode = 'public'"
        >
          校方公开办公电话
        </button>
        <button
          type="button"
          role="tab"
          :aria-selected="mode === 'local'"
          class="seg-item"
          @click="mode = 'local'"
        >
          我的本地联系人
        </button>
      </div>

      <input
        v-model="query"
        type="search"
        aria-label="搜索联系人"
        :placeholder="mode === 'public' ? '搜索部门、电话或邮箱' : '搜索姓名、部门、电话或邮箱'"
        class="glass-input w-full rounded-2xl px-4 py-2.5 text-sm"
      />
    </div>

    <!-- Public Directory -->
    <template v-if="mode === 'public'">
      <div class="flex flex-wrap items-center justify-between gap-2 px-1 text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
        <span>{{ publicSourceCaption }}</span>
        <span
          v-if="publicSource"
          :title="publicSourceUrl || undefined"
          class="miku-chamfer px-2 py-0.5 miku-badge-teal text-[10px] font-semibold"
        >
          {{ publicSourceBadge }}
        </span>
      </div>

      <div v-if="publicLoading" class="glass-panel rounded-3xl py-12 text-center text-sm text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
        正在加载校方公开办公电话…
      </div>

      <div v-else-if="publicError" role="alert" class="glass-panel rounded-2xl p-4 space-y-2 border-l-[3px] border-l-[var(--yy-border)]">
        <p class="text-xs text-[var(--yy-danger)] dark:text-[var(--yy-danger)] leading-relaxed">读取公开黄页失败：{{ publicError }}</p>
        <button type="button" class="chip" @click="loadPublicDirectory">重试</button>
      </div>

      <div v-else-if="filteredPublic.length" class="glass-panel rounded-3xl overflow-hidden">
        <article v-for="item in filteredPublic" :key="item.id" class="list-row p-4 flex items-start justify-between gap-3">
          <div class="min-w-0 break-words space-y-0.5">
            <h3 class="font-semibold text-sm">{{ item.name || item.department }}</h3>
            <p v-if="item.department && item.department !== item.name" class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
              {{ item.department }}
            </p>
            <p v-if="item.phone" class="text-sm font-medium text-[var(--yy-primary)] dark:text-[var(--yy-primary)] tabular-nums">
              {{ item.phone }}
            </p>
            <p v-if="item.email" class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">{{ item.email }}</p>
          </div>
          <button
            v-if="item.phone"
            type="button"
            class="chip shrink-0"
            @click="copyPhone(item.id, item.phone)"
          >
            {{ copiedKey === item.id ? '已复制' : copiedKey === `err:${item.id}` ? '复制失败' : '复制电话' }}
          </button>
        </article>
      </div>

      <div v-else class="glass-panel rounded-3xl py-12 text-center text-sm text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
        {{ query ? '没有匹配的部门或电话' : '暂无公开办公电话记录，可点击刷新黄页重试。' }}
      </div>
    </template>

    <!-- Local Contacts (untouched CRUD) -->
    <template v-else>
      <p v-if="error" role="alert" class="glass-panel rounded-2xl p-3 text-sm text-[var(--yy-danger)] dark:text-[var(--yy-danger)]">{{ error }}</p>
      <button v-if="!storageAvailable" type="button" class="chip" @click="reloadContacts">重新读取通讯录</button>
      <form v-if="formOpen" class="glass-panel rounded-3xl p-4 space-y-3" @submit.prevent="save">
        <h3 class="section-title">{{ editing ? '编辑联系人' : '添加联系人' }}</h3>
        <label class="block text-sm">姓名
          <input v-model="form.name" required maxlength="80" class="glass-input block mt-1 w-full rounded-xl px-3 py-2" />
        </label>
        <label class="block text-sm">部门
          <input v-model="form.department" maxlength="120" class="glass-input block mt-1 w-full rounded-xl px-3 py-2" />
        </label>
        <label class="block text-sm">电话
          <input v-model="form.phone" type="tel" maxlength="80" class="glass-input block mt-1 w-full rounded-xl px-3 py-2" />
        </label>
        <label class="block text-sm">邮箱
          <input v-model="form.email" type="email" maxlength="160" class="glass-input block mt-1 w-full rounded-xl px-3 py-2" />
        </label>
        <div class="flex gap-2">
          <button type="submit" class="miku-btn-primary rounded-full px-4 py-2 text-sm">保存</button>
          <button type="button" class="glass-pill rounded-full px-4 py-2 text-sm" @click="formOpen = false; error = ''">取消</button>
        </div>
      </form>
      <div v-if="filtered.length" class="glass-panel rounded-3xl overflow-hidden">
        <article v-for="c in filtered" :key="c.id" class="list-row p-4 space-y-2">
          <div class="flex justify-between items-start gap-2">
            <div class="min-w-0 break-words">
              <h3 class="font-semibold">{{ c.name }}</h3>
              <p v-if="c.department" class="text-xs text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">{{ c.department }}</p>
              <p v-if="c.phone" class="text-sm">{{ c.phone }}</p>
              <p v-if="c.email" class="text-sm">{{ c.email }}</p>
            </div>
            <div class="flex gap-2 shrink-0 text-xs">
              <button type="button" class="chip" @click="openForm(c)">编辑</button>
              <button type="button" class="chip" @click="confirmDelete = c.id">删除</button>
            </div>
          </div>
          <div v-if="confirmDelete === c.id" class="flex items-center gap-2 text-xs">
            <span>确定删除此联系人？</span>
            <button type="button" class="chip" @click="remove(c.id)">确认删除</button>
            <button type="button" class="chip" @click="confirmDelete = null">取消</button>
          </div>
        </article>
      </div>
      <div v-else class="glass-panel rounded-3xl py-12 text-center text-sm text-[var(--yy-text-muted)] dark:text-[var(--yy-text-muted)]">
        {{ query ? '没有匹配的联系人' : '暂无联系人，点击添加联系人开始。' }}
      </div>
    </template>
  </section>
</template>
