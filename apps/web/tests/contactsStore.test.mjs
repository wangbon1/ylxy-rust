import test from 'node:test'
import assert from 'node:assert/strict'
import { contactStorageKey, ContactsConflictError, readContacts, searchContacts, writeContacts } from '../src/contactsStore.ts'

function memoryStorage(initial = null) {
  let value = initial
  return {
    getItem(key) { assert.equal(key, contactStorageKey); return value },
    setItem(key, next) { assert.equal(key, contactStorageKey); value = next },
  }
}

const contact = { id: 'test-1', name: '测试联系人', department: '', phone: '', email: '' }

test('搜索支持姓名、部门、电话和邮箱', () => {
  const item = { ...contact, department: '测试部门', phone: '12345', email: 'Test@example.org' }
  for (const q of ['联系人', '部门', '234', 'TEST@']) assert.deepEqual(searchContacts([item], q), [item])
  assert.deepEqual(searchContacts([item], '不存在'), [])
})

test('新增、修改、删除后可重新读取', () => {
  const storage = memoryStorage()
  let raw = readContacts(storage).raw
  raw = writeContacts(storage, [contact], raw)
  assert.deepEqual(readContacts(storage).contacts, [contact])
  const edited = { ...contact, department: '测试部门' }
  raw = writeContacts(storage, [edited], raw)
  assert.deepEqual(readContacts(storage).contacts, [edited])
  writeContacts(storage, [], raw)
  assert.deepEqual(readContacts(storage).contacts, [])
})

test('损坏数据及重复 ID 拒绝读取且原数据保留', () => {
  for (const raw of ['{', '{}', JSON.stringify([contact, contact])]) {
    const storage = memoryStorage(raw)
    assert.throws(() => readContacts(storage))
    assert.equal(storage.getItem(contactStorageKey), raw)
  }
})

test('检测到其他位置写入时保留新数据', () => {
  const storage = memoryStorage()
  const before = readContacts(storage).raw
  const changed = writeContacts(storage, [contact], before)
  assert.throws(() => writeContacts(storage, [], before), ContactsConflictError)
  assert.equal(storage.getItem(contactStorageKey), changed)
})

test('存储失败向调用方报告', () => {
  const storage = { getItem: () => null, setItem: () => { throw new Error('quota') } }
  assert.throws(() => writeContacts(storage, [contact], null), /quota/)
  assert.throws(() => readContacts({ ...storage, getItem: () => { throw new Error('denied') } }), /denied/)
})
