import { invoke } from '@tauri-apps/api/core'

export interface Cell {
  text: string
  fg: number[] | null
  bg: number[] | null
  bold: boolean
  italic: boolean
  underline: boolean
  wide: 0 | 1 | 2
}

export interface Snapshot {
  id: number
  revision: number
  cols: number
  rows: number
  title: string
  cursor: { x: number; y: number; visible: boolean }
  lines: Cell[][]
  exited: boolean
  history_len: number
  bracketed_paste?: boolean
}

export const createTerminal = (cols: number, rows: number) =>
  invoke<number>('terminal_create', { cols, rows })
export const inputTerminal = (id: number, text: string) =>
  invoke<void>('terminal_input', { id, text })
export const resizeTerminal = (id: number, cols: number, rows: number) =>
  invoke<void>('terminal_resize', { id, cols, rows })
export const snapshotTerminal = (id: number, revision: number | null) =>
  invoke<Snapshot | null>('terminal_snapshot', { id, revision })
export const closeTerminal = (id: number) => invoke<void>('terminal_close', { id })

export interface TerminalKey {
  key: string
  ctrlKey: boolean
  altKey: boolean
  shiftKey: boolean
  metaKey: boolean
  isComposing?: boolean
}

/** Printable text and IME commits go through the textarea's input event. */
export function encodeTerminalKey(event: TerminalKey): string | null {
  if (event.isComposing || event.metaKey) return null
  // Preserve desktop copy/paste shortcuts for the textarea and host application.
  if (event.ctrlKey && event.shiftKey && /^[a-z]$/i.test(event.key)) return null
  const modifier = 1 + Number(event.shiftKey) + 2 * Number(event.altKey) + 4 * Number(event.ctrlKey)
  const directions: Record<string, string> = {
    ArrowUp: 'A', ArrowDown: 'B', ArrowRight: 'C', ArrowLeft: 'D', Home: 'H', End: 'F',
  }
  const direction = directions[event.key]
  if (direction) return modifier === 1 ? `\x1b[${direction}` : `\x1b[1;${modifier}${direction}`
  const tilde: Record<string, number> = {
    Insert: 2, Delete: 3, PageUp: 5, PageDown: 6,
    F5: 15, F6: 17, F7: 18, F8: 19, F9: 20, F10: 21, F11: 23, F12: 24,
  }
  const code = tilde[event.key]
  if (code) return modifier === 1 ? `\x1b[${code}~` : `\x1b[${code};${modifier}~`
  if (/^F[1-4]$/.test(event.key)) {
    const final = String.fromCharCode(79 + Number(event.key.slice(1)))
    return modifier === 1 ? `\x1bO${final}` : `\x1b[1;${modifier}${final}`
  }
  if (event.key === 'Tab') return event.shiftKey ? '\x1b[Z' : '\t'
  if (event.key === 'Escape') return '\x1b'
  if (event.key === 'Enter') return event.altKey ? '\x1b\r' : '\r'
  if (event.key === 'Backspace') return event.altKey ? '\x1b\x7f' : '\x7f'
  if (event.ctrlKey) {
    if (event.key === ' ') return '\x00'
    const ascii = event.key.toUpperCase().charCodeAt(0)
    if (event.key.length === 1 && ascii >= 64 && ascii <= 95) {
      return `${event.altKey ? '\x1b' : ''}${String.fromCharCode(ascii - 64)}`
    }
    if (event.key === '?') return '\x7f'
  }
  if (event.altKey && Array.from(event.key).length === 1) return `\x1b${event.key}`
  return null
}

/** Bracketed paste is a terminal mode set by the application running in the PTY. */
export function encodeTerminalPaste(text: string, bracketed: boolean): string {
  // A pasted closing marker must not escape the application's paste transaction.
  const content = text.replaceAll('\x1b', '').replace(/\r\n|\n/g, '\r')
  return bracketed ? `\x1b[200~${content}\x1b[201~` : content
}
