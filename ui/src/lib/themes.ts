import catalogue from './themes.json' with { type: 'json' }

export interface ThemePreset {
  name: string
  label: string
  kind: 'dark' | 'light'
  surface: string
  panel: string
  text: string
  muted: string
  accent: string
  ansi: string[]
}

export const themes: readonly ThemePreset[] = catalogue as ThemePreset[]

export function filterThemes(query: string, kind: 'all' | 'dark' | 'light'): readonly ThemePreset[] {
  const needle = query.trim().toLocaleLowerCase()
  return themes.filter(theme =>
    (kind === 'all' || theme.kind === kind) &&
    `${theme.label} ${theme.name}`.toLocaleLowerCase().includes(needle),
  )
}

export function resolveTheme(name: string, followSystem: boolean, systemDark: boolean): ThemePreset {
  const selected = themes.find(theme => theme.name === name) ?? themes[0]
  if (!followSystem || (selected.kind === 'dark') === systemDark) return selected
  const fallback = systemDark ? 'weft-dark' : 'weft-light'
  return themes.find(theme => theme.name === fallback) ?? selected
}
