import { ref } from 'vue'
export type TabKey = 'timetable'|'academic'|'portal'|'apps'|'contacts'|'settings'
// Fixed standard-edition dock. All pages remain accessible through More.
export const dockTabs=ref<TabKey[]>(['timetable','academic','portal'])
