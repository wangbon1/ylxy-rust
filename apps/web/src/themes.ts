export const themes = [
  { id: 'mint', name: '初音晴空', dark: false, colors: ['#39c5bb', '#e12885'] },
  { id: 'sakura', name: '樱雾晨光', dark: false, colors: ['#d85b87', '#f3b7cc'] },
  { id: 'lavender', name: '薰衣星河', dark: false, colors: ['#7864c5', '#c3b4f3'] },
  { id: 'night', name: '星夜舞台', dark: true, colors: ['#7af2e8', '#433774'] },
] as const

export type ThemeId = (typeof themes)[number]['id']

export function isThemeId(value: string | null): value is ThemeId {
  return themes.some((theme) => theme.id === value)
}
