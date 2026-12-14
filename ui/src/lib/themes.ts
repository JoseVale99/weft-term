import catalogue from '../../shared/themes.json' with { type: 'json' }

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

export function filterThemes(query: string, kind: 'all' | 'dark' | 'light', catalog = themes): readonly ThemePreset[] {
  const needle = query.trim().toLocaleLowerCase()
  return catalog.filter(theme =>
    (kind === 'all' || theme.kind === kind) &&
    `${theme.label} ${theme.name}`.toLocaleLowerCase().includes(needle),
  )
}

export function resolveTheme(name: string, followSystem: boolean, systemDark: boolean, catalog = themes): ThemePreset {
  const selected = catalog.find(theme => theme.name === name) ?? themes[0]
  if (!followSystem || (selected.kind === 'dark') === systemDark) return selected
  const fallback = systemDark ? 'weft-dark' : 'weft-light'
  return themes.find(theme => theme.name === fallback) ?? selected
}

export const ansiNames = ['black', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'white'] as const
type ThemeGroup = Record<typeof ansiNames[number], string>

export interface CustomTheme {
  name: string
  terminal: { background: string; foreground: string; cursor: string }
  normal: ThemeGroup
  bright: ThemeGroup
  special: { selection: string; border: string }
}

export function createCustomTheme(name: string, base: ThemePreset): CustomTheme {
  const group = (start: number) => Object.fromEntries(
    ansiNames.map((key, i) => [key, base.ansi[start + i]]),
  ) as ThemeGroup
  return {
    name,
    terminal: { background: base.surface, foreground: base.text, cursor: base.accent },
    normal: group(0),
    bright: group(8),
    special: { selection: '', border: '' },
  }
}

function displayColor(value: string, fallback: string): string {
  const color = value.trim().toLowerCase()
  return /^#[0-9a-f]{6}$/.test(color) ? color : fallback
}

export function customPreset(custom: CustomTheme): ThemePreset {
  const surface = displayColor(custom.terminal.background, themes[0].surface)
  const [r, g, b] = channels(surface)
  const base = resolveTheme('weft-dark', true, r * .2126 + g * .7152 + b * .0722 < 145)
  const text = displayColor(custom.terminal.foreground, base.text)
  return {
    name: custom.name,
    label: custom.name,
    kind: base.kind,
    surface,
    text,
    panel: `color-mix(in srgb, ${surface} 92%, ${text})`,
    muted: `color-mix(in srgb, ${text} 75%, ${surface})`,
    accent: displayColor(custom.terminal.cursor, base.accent),
    ansi: [custom.normal, custom.bright].flatMap((group, i) =>
      ansiNames.map((key, j) => displayColor(group[key], base.ansi[i * 8 + j]))),
  }
}

function channels(hex: string): [number, number, number] {
  return [1, 3, 5].map(start => Number.parseInt(hex.slice(start, start + 2), 16)) as [number, number, number]
}

export function terminalPalette(theme: ThemePreset) {
  return {
    name: theme.name,
    foreground: channels(theme.text),
    background: channels(theme.surface),
    ansi: theme.ansi.map(channels),
  }
}
