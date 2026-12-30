<script setup lang="ts">
import { computed, ref } from 'vue'
import { ContactsConflictError, readContacts, searchContacts, writeContacts, type Contact } from '../contactsStore'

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
  <section class="space-y-4 max-w-3xl">
    <div class="glass-panel rounded-3xl p-4 sm:p-5 space-y-3">
      <div class="flex items-center justify-between gap-3">
        <div>
          <h2 class="text-lg font-bold">本地通讯录</h2>
          <p class="text-xs mt-1 text-[#3B5B64] dark:text-[#9CC7CC]">仅保存在此设备，需手动添加联系人。校园通讯录同步尚未接入。</p>
        </div>
        <button type="button" class="miku-btn-primary rounded-full px-4 py-2 text-sm font-semibold shrink-0"
          :disabled="!storageAvailable" @click="openForm()">添加联系人</button>
      </div>
      <input v-model="query" type="search" aria-label="搜索联系人" placeholder="搜索姓名、部门、电话或邮箱"
        class="glass-input w-full rounded-2xl px-4 py-2.5 text-sm" />
    </div>
    <p v-if="error" role="alert" class="glass-panel rounded-2xl p-3 text-sm text-[#A61458] dark:text-[#FF99C8]">{{ error }}</p>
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
            <p v-if="c.department" class="text-xs text-[#3B5B64] dark:text-[#9CC7CC]">{{ c.department }}</p>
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
    <div v-else class="glass-panel rounded-3xl py-12 text-center text-sm text-[#3B5B64] dark:text-[#9CC7CC]">
      {{ query ? '没有匹配的联系人' : '暂无联系人，点击添加联系人开始。' }}
    </div>
  </section>
</template>
