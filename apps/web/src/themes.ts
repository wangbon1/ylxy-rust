// 保留旧ID以兼容已保存偏好；视觉统一采用已验收的校园浅深色。
export const themes = [
  { id: 'mint', name: '校园浅色', dark: false, colors: ['#155fc1', '#07756e'] },
  { id: 'sakura', name: '校园浅色 · 樱色偏好', dark: false, colors: ['#155fc1', '#cd5a89'] },
  { id: 'lavender', name: '校园浅色 · 紫色偏好', dark: false, colors: ['#155fc1', '#7864c5'] },
  { id: 'night', name: '校园深色', dark: true, colors: ['#8abeff', '#6bd8c5'] },
] as const
export type ThemeId = typeof themes[number]['id']
export function isThemeId(value:string|null):value is ThemeId{return themes.some(t=>t.id===value)}
