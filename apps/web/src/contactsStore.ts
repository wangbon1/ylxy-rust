export interface Contact {
  id: string
  name: string
  department: string
  phone: string
  email: string
}

export const contactStorageKey = 'ylxy-local-contacts-v1'
type ContactStorage = Pick<Storage, 'getItem' | 'setItem'>

export function readContacts(storage: ContactStorage): { contacts: Contact[]; raw: string | null } {
  const raw = storage.getItem(contactStorageKey)
  if (raw === null) return { contacts: [], raw }
  const data: unknown = JSON.parse(raw)
  if (!Array.isArray(data) || !data.every((c: unknown) => {
    if (!c || typeof c !== 'object') return false
    const item = c as Record<string, unknown>
    return ['id', 'name', 'department', 'phone', 'email'].every((key) => typeof item[key] === 'string')
      && !!item.id && !!item.name
  }) || new Set(data.map((c: Contact) => c.id)).size !== data.length) {
    throw new Error('通讯录数据格式异常')
  }
  return { contacts: data as Contact[], raw }
}

export class ContactsConflictError extends Error {}

export function searchContacts(contacts: Contact[], query: string): Contact[] {
  const q = query.trim().toLowerCase()
  return contacts.filter((c) => !q || [c.name, c.department, c.phone, c.email]
    .some((value) => value.toLowerCase().includes(q)))
    .sort((a, b) => a.name.localeCompare(b.name, 'zh-CN'))
}

export function writeContacts(storage: ContactStorage, contacts: Contact[], expectedRaw: string | null): string {
  if (storage.getItem(contactStorageKey) !== expectedRaw) throw new ContactsConflictError('通讯录已在其他位置变更')
  const raw = JSON.stringify(contacts)
  storage.setItem(contactStorageKey, raw)
  return raw
}
