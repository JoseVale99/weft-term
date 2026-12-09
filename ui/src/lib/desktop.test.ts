import assert from 'node:assert/strict'
import test from 'node:test'
import { encodeTerminalKey, encodeTerminalPaste, type TerminalKey } from './desktop.ts'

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
