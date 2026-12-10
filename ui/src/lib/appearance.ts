import type { CustomTheme } from './themes'

export const shortcutLabels = {
  new_tab: 'Nueva pestaña',
  close_tab: 'Cerrar pestaña',
  split_right: 'Dividir a la derecha',
  split_down: 'Dividir abajo',
  next_pane: 'Enfocar siguiente panel',
  search: 'Buscar en el espacio',
} as const

export type Shortcut = keyof typeof shortcutLabels
export const shortcutKeys = [
  ...Array.from('ABDEFGHIJKLMNOPQRSTUWXYZ', letter => `Key${letter}`),
  'ArrowLeft', 'ArrowDown', 'ArrowUp', 'ArrowRight',
]

export const shortcutKeyLabel = (code: string) => ({
  ArrowLeft: '←', ArrowDown: '↓', ArrowUp: '↑', ArrowRight: '→',
}[code] ?? code.replace(/^Key/, ''))

export const defaultAppearance = {
  terminal: { theme: 'weft-dark', font_size: 15 },
  themes: [] as CustomTheme[],
  desktop: {
    follow_system_theme: false,
    window_palette: 'dark' as 'dark' | 'light',
    theme_scope: 'terminal' as 'terminal' | 'application',
    use_terminal_accent: false,
    show_explorer: false,
    font_family: '',
    cursor: 'underline' as 'underline' | 'bar' | 'block',
    density: 'normal' as 'compact' | 'normal' | 'comfortable',
    shortcuts: {
      new_tab: 'KeyT', close_tab: 'KeyW', split_right: 'ArrowRight',
      split_down: 'ArrowDown', next_pane: 'ArrowLeft', search: 'KeyF',
    } satisfies Record<Shortcut, string>,
  },
}

export type Appearance = typeof defaultAppearance

export function shortcutAction(event: {
  code: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean;
  altKey: boolean; isComposing: boolean; getModifierState: (key: string) => boolean;
}, shortcuts: Appearance['desktop']['shortcuts']): Shortcut | undefined {
  if (event.isComposing || event.getModifierState('AltGraph') || event.altKey ||
      !event.shiftKey || !(event.ctrlKey || event.metaKey)) return
  return (Object.keys(shortcutLabels) as Shortcut[]).find(action => shortcuts[action] === event.code)
}

export const terminalFont = (family: string) =>
  family.trim() ? `${JSON.stringify(family.trim())}, monospace` : 'ui-monospace, "DejaVu Sans Mono", monospace'

export const spacing = {
  compact: { padding: 8, height: 1.25 },
  normal: { padding: 12, height: 1.45 },
  comfortable: { padding: 16, height: 1.7 },
}
