import type { CustomTheme } from './themes'

const letters = Array.from('ABCDEFGHIJKLMNOPQRSTUVWXYZ', letter => `Key${letter}`)
const arrows = ['ArrowLeft', 'ArrowDown', 'ArrowUp', 'ArrowRight']

export const shortcutGroups = {
  commandShift: { label: 'Ctrl / Cmd + Shift', keys: [...letters, ...arrows] },
  commandAltShift: { label: 'Ctrl / Cmd + Alt + Shift', keys: [...letters, ...arrows] },
  command: { label: 'Ctrl / Cmd', keys: ['Comma', 'Period', 'Semicolon', 'KeyS', 'KeyW', 'F2', 'F4'] },
  shift: { label: 'Shift', keys: ['PageUp', 'PageDown', ...arrows] },
  plain: { label: 'Sin modificador', keys: ['End', 'Home', 'Escape', 'Insert'] },
} as const

export const shortcuts = {
  new_tab: { label: 'Nueva pestaña', group: 'commandShift', key: 'KeyT' },
  close_tab: { label: 'Cerrar pestaña', group: 'commandShift', key: 'KeyW' },
  split_right: { label: 'Dividir a la derecha', group: 'commandShift', key: 'ArrowRight' },
  split_down: { label: 'Dividir abajo', group: 'commandShift', key: 'ArrowDown' },
  next_pane: { label: 'Enfocar siguiente panel', group: 'commandShift', key: 'ArrowLeft' },
  search: { label: 'Buscar en el espacio', group: 'commandShift', key: 'KeyF' },
  copy: { label: 'Copiar selección de terminal', group: 'commandShift', key: 'KeyC' },
  paste: { label: 'Pegar en la terminal', group: 'commandShift', key: 'KeyV' },
  reopen_tab: { label: 'Reabrir última pestaña', group: 'commandAltShift', key: 'KeyT' },
  close_pane: { label: 'Cerrar panel dividido', group: 'commandAltShift', key: 'KeyW' },
  rename_tab: { label: 'Renombrar pestaña', group: 'commandAltShift', key: 'KeyR' },
  toggle_explorer: { label: 'Abrir o cerrar el explorador', group: 'commandAltShift', key: 'KeyE' },
  toggle_blocks: { label: 'Abrir o cerrar los bloques', group: 'commandAltShift', key: 'KeyB' },
  toggle_sessions: { label: 'Mostrar u ocultar sesiones', group: 'commandAltShift', key: 'KeyL' },
  save_workspace: { label: 'Guardar espacio', group: 'commandAltShift', key: 'KeyS' },
  settings: { label: 'Abrir Ajustes', group: 'command', key: 'Comma' },
  save_file: { label: 'Guardar archivo en el editor', group: 'command', key: 'KeyS' },
  close_file: { label: 'Cerrar archivo en el editor', group: 'command', key: 'KeyW' },
  scroll_up: { label: 'Subir por el historial', group: 'shift', key: 'PageUp' },
  scroll_down: { label: 'Bajar por el historial', group: 'shift', key: 'PageDown' },
  return_live: { label: 'Volver al final de la terminal', group: 'plain', key: 'End' },
  clear_selection: { label: 'Cancelar selección de terminal', group: 'plain', key: 'Escape' },
} as const

export type Shortcut = keyof typeof shortcuts
export type ShortcutBindings = Record<Shortcut, string>
export const shortcutEntries = Object.entries(shortcuts) as [Shortcut, (typeof shortcuts)[Shortcut]][]

export const shortcutKeyLabel = (code: string) => ({
  ArrowLeft: '←', ArrowDown: '↓', ArrowUp: '↑', ArrowRight: '→',
  Comma: ',', Period: '.', Semicolon: ';', PageUp: 'Re Pág', PageDown: 'Av Pág',
  End: 'Fin', Home: 'Inicio', Escape: 'Esc', Insert: 'Insert',
}[code] ?? code.replace(/^Key/, ''))

const shortcutPrefixes = {
  commandShift: 'Ctrl ⇧',
  commandAltShift: 'Ctrl ⌥ ⇧',
  command: 'Ctrl',
  shift: '⇧',
  plain: '',
} as const

/** Human text for one binding, e.g. `Ctrl ⇧ T`, for menus and tooltips. */
export function shortcutHint(action: Shortcut, bindings: ShortcutBindings): string {
  const prefix = shortcutPrefixes[shortcuts[action].group]
  const key = shortcutKeyLabel(bindings[action])
  return prefix ? `${prefix} ${key}` : key
}

export function shortcutConflict(bindings: ShortcutBindings): boolean {
  return new Set(shortcutEntries.map(([action, item]) => `${item.group}:${bindings[action]}`)).size !== shortcutEntries.length
}

export const promptSymbols = { chevron: '>', dollar: '$', colon: ':' } as const

/** Desktop settings baked into the shell startup environment of each PTY. */
const shellIntegrationKeys = [
  'terminal_context', 'listing_icons', 'prompt_host', 'prompt_user', 'prompt_time',
  'prompt_node', 'prompt_hide_directory', 'prompt_hide_git', 'prompt_symbol',
] as const

/** Whether saving would require restarting the shells to apply the new values. */
export function shellIntegrationChanged(
  before: Appearance['desktop'], after: Appearance['desktop'],
): boolean {
  return shellIntegrationKeys.some(key => before[key] !== after[key])
}

export type PromptElement = 'user' | 'host' | 'directory' | 'git' | 'time' | 'node'

const promptElementKeys: Record<PromptElement, keyof Appearance['desktop']> = {
  user: 'prompt_user',
  host: 'prompt_host',
  directory: 'prompt_hide_directory',
  git: 'prompt_hide_git',
  time: 'prompt_time',
  node: 'prompt_node',
}

/** Prompt segments the user can toggle; hidden settings read inverted. */
export function promptElementEnabled(desktop: Appearance['desktop'], element: PromptElement): boolean {
  const key = promptElementKeys[element]
  return element === 'directory' || element === 'git' ? !desktop[key] : desktop[key] === true
}

export function setPromptElement(desktop: Appearance['desktop'], element: PromptElement, enabled: boolean): void {
  const key = promptElementKeys[element]
  desktop[key] = (element === 'directory' || element === 'git' ? !enabled : enabled) as never
}

export const promptElements: PromptElement[] = ['user', 'host', 'directory', 'git', 'time', 'node']

export const defaultAppearance = {
  terminal: { theme: 'weft-dark', font_size: 15, opacity: 100 },
  themes: [] as CustomTheme[],
  desktop: {
    language: 'es' as 'es' | 'en',
    follow_system_theme: false,
    window_palette: 'dark' as 'dark' | 'light',
    theme_scope: 'terminal' as 'terminal' | 'application',
    use_terminal_accent: false,
    show_explorer: false,
    terminal_context: false,
    prompt_host: false,
    prompt_user: false,
    prompt_time: false,
    prompt_node: false,
    prompt_hide_directory: false,
    prompt_symbol: 'chevron' as keyof typeof promptSymbols,
    prompt_hide_git: false,
    vertical_tabs: false,
    tab_close_left: false,
    listing_icons: false,
    font_family: '',
    cursor: 'underline' as 'underline' | 'bar' | 'block',
    density: 'normal' as 'compact' | 'normal' | 'comfortable',
    shortcuts: Object.fromEntries(shortcutEntries.map(([action, item]) => [action, item.key])) as ShortcutBindings,
  },
}

export type Appearance = typeof defaultAppearance

export function shortcutAction(event: {
  code: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean;
  altKey: boolean; isComposing: boolean; getModifierState: (key: string) => boolean;
}, shortcuts: Appearance['desktop']['shortcuts']): Shortcut | undefined {
  if (event.isComposing || event.getModifierState('AltGraph')) return
  const command = event.ctrlKey || event.metaKey
  if (event.altKey && (!command || !event.shiftKey)) return
  const group = command
    ? event.shiftKey ? (event.altKey ? 'commandAltShift' : 'commandShift') : 'command'
    : event.shiftKey ? 'shift' : 'plain'
  return shortcutEntries.find(([action, item]) => item.group === group && shortcuts[action] === event.code)?.[0]
}

export const terminalFont = (family: string) =>
  family.trim() ? `${JSON.stringify(family.trim())}, monospace` : 'ui-monospace, "DejaVu Sans Mono", monospace'

export const spacing = {
  compact: { padding: 8, height: 1.25 },
  normal: { padding: 12, height: 1.45 },
  comfortable: { padding: 16, height: 1.7 },
}
