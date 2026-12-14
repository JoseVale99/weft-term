import { translate } from './messages.ts'
import assert from 'node:assert/strict'
import test from 'node:test'
import { currentNodeVersion, encodeTerminalKey, encodeTerminalMouse, encodeTerminalPaste, executeCommand, mouseActive, terminalLinkAt, type TerminalKey, type TerminalMouse } from './desktop.ts'

import { moveWithinGroup, panes, projectPanelWidth, remapPane, sessionNumber, splitRatio } from './layout.ts'
import { defaultAppearance, promptElementEnabled, promptElements, setPromptElement, shellIntegrationChanged, shortcutAction, shortcutConflict, shortcutEntries, shortcutGroups } from './appearance.ts'

const key = (value: string, overrides: Partial<TerminalKey> = {}) => encodeTerminalKey({
  key: value, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...overrides,
})

test('terminal navigation encodes VT keys and modifiers', () => {
  assert.equal(key('ArrowUp'), '\x1b[A')
  assert.equal(key('ArrowLeft', { ctrlKey: true }), '\x1b[1;5D')
  assert.equal(key('ArrowDown', { shiftKey: true, altKey: true }), '\x1b[1;4B')
  assert.equal(key('Tab', { shiftKey: true }), '\x1b[Z')
  assert.equal(key('F1'), '\x1bOP')
  assert.equal(key('F4'), '\x1bOS')
  assert.equal(key('F12', { ctrlKey: true }), '\x1b[24;5~')
  assert.equal(key('Home'), '\x1b[H')
  assert.equal(key('Delete'), '\x1b[3~')
  assert.equal(key('Enter'), '\r')
  assert.equal(key('Backspace'), '\x7f')
})

test('Control and Alt input reaches the shell without consuming desktop shortcuts', () => {
  assert.equal(key('c', { ctrlKey: true }), '\x03')
  assert.equal(key(' ', { ctrlKey: true }), '\x00')
  assert.equal(key('x', { altKey: true }), '\x1bx')
  assert.equal(key('c', { ctrlKey: true, shiftKey: true }), null)
  assert.equal(key('t', { ctrlKey: true, shiftKey: true }), null)
  assert.equal(key('v', { metaKey: true }), null)
})

test('printable text and composing input use the textarea commit path once', () => {
  assert.equal(key('a'), null)
  assert.equal(key('🙂'), null)
  assert.equal(key('a', { isComposing: true }), null)
  assert.equal(key('Enter', { isComposing: true }), null)
})

test('a picked prompt choice executes at once with a final Enter', () => {
  assert.deepEqual(executeCommand('nvm use 22.23.0', false), ['nvm use 22.23.0', '\r'])
  assert.deepEqual(executeCommand('cd -- ..', true), ['\x1b[200~cd -- ..\x1b[201~', '\r'])
})

test('the prompt reveals the active Node version for the picker', () => {
  assert.equal(currentNodeVersion('jz host ~/x ⑂ main Node v22.23.0\n>'), 'v22.23.0')
  // Older prompts remain visible: the last one printed wins.
  const screen = '> git switch\nNode v14.21.3\n> nvm use 16.20.2\nNode v16.20.2\n>'
  assert.equal(currentNodeVersion(screen), 'v16.20.2')
  assert.equal(currentNodeVersion('sin node aqui'), null)
  assert.equal(currentNodeVersion('Node v22\n>'), null)
})

const mouse: TerminalMouse = { button: 0, action: 'press' }

test('mouse events encode as xterm SGR or X10 frames', () => {
  assert.equal(encodeTerminalMouse({ ...mouse }, 3, 4, true), '\x1b[<0;4;5M')
  assert.equal(encodeTerminalMouse({ ...mouse, action: 'release' }, 3, 4, true), '\x1b[<0;4;5m')
  assert.equal(encodeTerminalMouse({ ...mouse, motion: true }, 0, 0, true), '\x1b[<32;1;1M')
  assert.equal(encodeTerminalMouse({ ...mouse, button: 64 }, 9, 2, true), '\x1b[<64;10;3M')
  assert.equal(encodeTerminalMouse({ ...mouse, ctrl: true, shift: true }, 1, 1, true), '\x1b[<20;2;2M')
  assert.equal(encodeTerminalMouse({ ...mouse }, 3, 4, false), '\x1b[M $%')
  // X10 release reports button 3 instead of the real one.
  assert.equal(encodeTerminalMouse({ ...mouse, action: 'release' }, 3, 4, false), '\x1b[M#$%')
})

test('mouse tracking decides between forwarding and selecting', () => {
  assert.equal(mouseActive(undefined), false)
  assert.equal(mouseActive({ click: false, drag: false, any: false, sgr: true }), false)
  assert.equal(mouseActive({ click: true, drag: false, any: false, sgr: false }), true)
  assert.equal(mouseActive({ click: false, drag: true, any: false, sgr: false }), true)
})

test('paste uses the PTY mode and prevents embedded bracket terminators', () => {
  assert.equal(encodeTerminalPaste('one\r\ntwo\n', false), 'one\rtwo\r')
  assert.equal(encodeTerminalPaste('text', true), '\x1b[200~text\x1b[201~')
  assert.equal(encodeTerminalPaste('hi\x1b[201~', true), '\x1b[200~hi[201~\x1b[201~')
})

const cells = (text: string): import('./desktop.ts').Cell[] => Array.from(text).map((text) => ({
  text, fg: null, bg: null, bold: false, italic: false, underline: false, wide: 1,
}))

test('selection copies a forward or backward span and trims terminal padding', async () => {
  const { selectionText } = await import('./desktop.ts')
  const lines = [cells('one  '), cells('two  '), cells('three')]
  const start = { row: 0, column: 1 }
  const end = { row: 2, column: 3 }
  assert.equal(selectionText(lines, start, end), 'ne\ntwo\nthr')
  assert.equal(selectionText(lines, end, start), 'ne\ntwo\nthr')
  assert.equal(selectionText(lines, start, start), '')
  assert.equal(selectionText([], start, end), '')
  assert.equal(selectionText(lines, { row: -1, column: -5 }, { row: 99, column: 99 }), 'one\ntwo\nthree')
})

test('selection includes wide glyphs once even when starting on their trailing cell', async () => {
  const { selectionText } = await import('./desktop.ts')
  const line = cells('a界 b')
  line[1].wide = 2
  line[2].wide = 0
  line[2].text = ''
  assert.equal(selectionText([line], { row: 0, column: 1 }, { row: 0, column: 3 }), '界')
  assert.equal(selectionText([line], { row: 0, column: 2 }, { row: 0, column: 3 }), '界')
  assert.equal(selectionText([line], { row: 0, column: 3 }, { row: 0, column: 1 }), '界')
  assert.equal(selectionText([line], { row: 0, column: 0 }, { row: 0, column: 4 }), 'a界b')
})

test('nested panes retain reading order and divider ratios stay representable in the Rust tree', () => {
  assert.deepEqual(panes({ Split: {
    orientation: 'SideBySide', ratio: 64, first: { Leaf: 1 },
    second: { Split: { orientation: 'Stacked', ratio: 40, first: { Leaf: 5 }, second: { Leaf: 9 } } },
  } }), [1, 5, 9])
  assert.deepEqual([-1, 32.6, 95].map(splitRatio), [10, 33, 90])
})

test('tab dragging and keyboard reordering preserve the pinned group', () => {
  const tabs = [1, 2, 3, 4].map(id => ({ id, pinned: id === 1 }))
  assert.deepEqual(moveWithinGroup(tabs, 2, 4).map(tab => tab.id), [1, 3, 4, 2])
  assert.deepEqual(moveWithinGroup(tabs, 4, 2).map(tab => tab.id), [1, 4, 2, 3])
  assert.deepEqual(moveWithinGroup(tabs, 1, 3), tabs)
})

test('desktop bindings respect remapping, terminal shortcuts, and native composition', () => {
  const binding = { ...defaultAppearance.desktop.shortcuts, search: 'KeyS' }
  const event = {
    code: 'KeyS', ctrlKey: true, shiftKey: true, metaKey: false,
    altKey: false, isComposing: false, getModifierState: () => false,
  }
  assert.equal(shortcutAction(event, binding), 'search')
  assert.equal(shortcutAction({ ...event, code: 'KeyF' }, binding), undefined)
  assert.equal(shortcutAction({ ...event, code: 'KeyC' }, binding), 'copy')
  assert.equal(shortcutAction({ ...event, isComposing: true }, binding), undefined)
  assert.equal(shortcutAction({ ...event, getModifierState: () => true }, binding), undefined)
})

test('every configurable shortcut dispatches with its chosen key and modifier group', () => {
  const defaults = defaultAppearance.desktop.shortcuts
  const modifiers = {
    commandShift: { ctrlKey: true, shiftKey: true, altKey: false },
    commandAltShift: { ctrlKey: true, shiftKey: true, altKey: true },
    command: { ctrlKey: true, shiftKey: false, altKey: false },
    shift: { ctrlKey: false, shiftKey: true, altKey: false },
    plain: { ctrlKey: false, shiftKey: false, altKey: false },
  }
  for (const [action, item] of shortcutEntries) {
    const occupied = shortcutEntries.filter(([, other]) => other.group === item.group).map(([other]) => defaults[other])
    const key = shortcutGroups[item.group].keys.find(code => !occupied.includes(code))
    assert.ok(key)
    const event = { code: key, ...modifiers[item.group], metaKey: false, isComposing: false, getModifierState: () => false }
    assert.equal(shortcutAction(event, defaults), undefined)
    const updated = { ...defaults, [action]: key }
    assert.equal(shortcutConflict(updated), false)
    assert.equal(shortcutAction(event, updated), action)
    assert.equal(shortcutAction({ ...event, code: defaults[action] }, updated), undefined)
  }
  assert.equal(shortcutConflict({ ...defaults, search: defaults.copy }), true)
})

test('session numbers follow the open tabs with the same label after closing and reopening', () => {
  const first = { id: 8, label: 'src-tauri' }
  const second = { id: 9, label: 'src-tauri' }
  const other = { id: 10, label: 'ui' }
  const reopened = { id: 15, label: 'src-tauri' }
  const label = (tab: typeof first) => tab.label

  assert.equal(sessionNumber([first, other, second], first, label), '#1')
  assert.equal(sessionNumber([first, other, second], second, label), '#2')
  assert.equal(sessionNumber([first, other, second], other, label), '')
  assert.equal(sessionNumber([other, second], second, label), '')
  assert.equal(sessionNumber([other, second, reopened], second, label), '#1')
  assert.equal(sessionNumber([other, second, reopened], reopened, label), '#2')
})

test('project panel resizing leaves room for the terminal and the open editor', () => {
  assert.equal(projectPanelWidth(54.6, true), 55)
  assert.equal(projectPanelWidth(120, true), 80)
  assert.equal(projectPanelWidth(0, true), 33)
  assert.equal(projectPanelWidth(0, false), 15)
  assert.equal(projectPanelWidth(25, false), 25)
})

test('local server addresses open from their cells including wrapped and bracketed output', () => {
  const line = (text: string) => [...text].map(text => ({
    text, fg: null, bg: null, bold: false, italic: false, underline: false, wide: 1 as const,
  }))
  assert.equal(terminalLinkAt([line(' INFO [http://127.0.0.1:8002].')], [0], { row: 0, column: 16 }), 'http://127.0.0.1:8002/')
  assert.equal(terminalLinkAt([line('http://local'), line('host:5173/   ')], [12, 0], { row: 1, column: 4 }), 'http://localhost:5173/')
  assert.equal(terminalLinkAt([line('Serving on [::1]:8000')], [0], { row: 0, column: 16 }), 'http://[::1]:8000/')
  assert.equal(terminalLinkAt([line('localhost:3000')], [0], { row: 0, column: 3 }), 'http://localhost:3000/')
  assert.equal(terminalLinkAt([line('http://localhost:99999')], [0], { row: 0, column: 8 }), undefined)
  assert.equal(terminalLinkAt([line('file:///etc/hosts')], [0], { row: 0, column: 8 }), undefined)
  assert.equal(terminalLinkAt([line('http://localhost:5173  ')], [0], { row: 0, column: 21 }), undefined)
})

test('saving a shell setting replaces every running pane id in the split layouts', () => {
  const layout: import('./layout.ts').Layout = { Split: {
    orientation: 'SideBySide', ratio: 50,
    first: { Leaf: 3 },
    second: { Split: { orientation: 'Stacked', ratio: 40, first: { Leaf: 7 }, second: { Leaf: 3 } } },
  } }
  assert.deepEqual(panes(remapPane(layout, 3, 12)), [12, 7, 12])
  assert.deepEqual(panes(remapPane({ Leaf: 5 }, 5, 9)), [9])
  assert.deepEqual(panes(remapPane(layout, 4, 12)), [3, 7, 3])
})

test('only settings baked into the shell startup trigger a restart on save', () => {
  const base = defaultAppearance.desktop
  assert.equal(shellIntegrationChanged(base, { ...base, font_size: 20 } as never), false)
  assert.equal(shellIntegrationChanged(base, { ...base, vertical_tabs: true }), false)
  assert.equal(shellIntegrationChanged(base, { ...base, terminal_context: true }), true)
  assert.equal(shellIntegrationChanged(base, { ...base, listing_icons: true }), true)
  assert.equal(shellIntegrationChanged(base, { ...base, prompt_user: true, prompt_time: true }), true)
  assert.equal(shellIntegrationChanged(base, { ...base, prompt_symbol: 'dollar' }), true)
})

test('prompt chips toggle their segments and read hidden settings inverted', () => {
  const desktop = structuredClone(defaultAppearance.desktop)
  assert.deepEqual(promptElements, ['user', 'host', 'directory', 'git', 'time', 'node'])
  for (const element of promptElements) {
    // Directory and Git are shown by default; the optional segments start off.
    assert.equal(promptElementEnabled(desktop, element), ['directory', 'git'].includes(element))
  }
  // Directory and Git chips map to the hide flags, so enabling writes false.
  setPromptElement(desktop, 'directory', true)
  assert.equal(desktop.prompt_hide_directory, false)
  setPromptElement(desktop, 'directory', false)
  assert.equal(desktop.prompt_hide_directory, true)
  setPromptElement(desktop, 'git', true)
  assert.equal(desktop.prompt_hide_git, false)
  // Plain elements write their own flag.
  setPromptElement(desktop, 'time', true)
  assert.equal(desktop.prompt_time, true)
  setPromptElement(desktop, 'time', false)
  assert.equal(desktop.prompt_time, false)
})

test('editor alerts follow the app language and retain native error details', () => {
  assert.equal(translate('es', '¿Guardar cambios?'), '¿Guardar cambios?')
  assert.equal(translate('en', '¿Guardar cambios?'), 'Save changes?')
  assert.equal(translate('en', 'No se pudo pegar: clipboard unavailable'), 'Could not paste: clipboard unavailable')
  assert.equal(translate('en', 'permission denied'), 'permission denied')
})

import { repaintBand, terminalPollDelay } from './repaint.ts'

test('cursor-only frames skip painting and changed rows include overhang', () => {
  const rows = Array.from({ length: 8 }, () => [])
  assert.equal(repaintBand(rows, [...rows]), null)
  assert.deepEqual(repaintBand(rows, rows.with(3, [])), { start: 2, end: 5 })
  assert.deepEqual(repaintBand(rows, rows.with(0, []).with(7, [])), { start: 0, end: 8 })
  assert.deepEqual(repaintBand(rows, rows.slice(2)), { start: 0, end: 6 })
})

import { mergeRows } from './desktop.ts'

test('compact frames restore columns, clear rows and reuse unchanged rows', () => {
  const original = mergeRows({ cols: 80, lines: [[], []] })
  const next = mergeRows({ cols: 80, lines: [null, []] }, original)
  assert.equal(next[0], original[0])
  assert.notEqual(next[1], original[1])
  assert.equal(next[1].length, 80)
  assert.equal(next[1][79].text, ' ')
  assert.equal(next[1][79], next[0][0])
})

test('hidden terminals throttle updates without delaying wake or shortening error retries', () => {
  assert.equal(terminalPollDelay(true, false, 8), 500)
  assert.equal(terminalPollDelay(true, false, 1000), 1000)
  assert.equal(terminalPollDelay(false, false, 8), 8)
  assert.equal(terminalPollDelay(false, true, 500), 0)
})
