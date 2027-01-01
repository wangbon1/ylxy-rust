import { ref } from 'vue'
export const tabKeys = ['timetable','academic','portal','apps','contacts','settings'] as const
export type TabKey = typeof tabKeys[number]
export const tabLabels: Record<TabKey,string> = {timetable:'课表',academic:'教务',portal:'门户',apps:'应用',contacts:'通讯录',settings:'设置'}
const defaults: TabKey[] = ['timetable','academic','portal']
export function parseDock(value:string|null):TabKey[] {
  try { const a=JSON.parse(value??'null'); if(Array.isArray(a)&&a.length===3&&new Set(a).size===3&&a.every(k=>tabKeys.includes(k))) return a } catch {}
  return [...defaults]
}
export const dockTabs=ref<TabKey[]>(parseDock(localStorage.getItem('ylxy-dock')))
export function setDockTab(index:number,key:TabKey) {
  if(index<0||index>2||!tabKeys.includes(key)) return
  const next=[...dockTabs.value]; const other=next.indexOf(key)
  if(other>=0) next[other]=next[index]
  next[index]=key; dockTabs.value=next; localStorage.setItem('ylxy-dock',JSON.stringify(next))
}
