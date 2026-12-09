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
