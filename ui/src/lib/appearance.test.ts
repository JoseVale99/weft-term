import test from 'node:test'
import assert from 'node:assert/strict'
import { defaultAppearance, shortcutHint } from './appearance.ts'

const bindings = defaultAppearance.desktop.shortcuts

test('menu hints name the modifiers and the key', () => {
  assert.equal(shortcutHint('new_tab', bindings), 'Ctrl ⇧ T')
  assert.equal(shortcutHint('split_right', bindings), 'Ctrl ⇧ →')
  assert.equal(shortcutHint('close_pane', bindings), 'Ctrl ⌥ ⇧ W')
  assert.equal(shortcutHint('settings', bindings), 'Ctrl ,')
})

test('hints without modifiers only name the key', () => {
  assert.equal(shortcutHint('scroll_up', bindings), '⇧ Re Pág')
  assert.equal(shortcutHint('return_live', bindings), 'Fin')
  assert.equal(shortcutHint('clear_selection', bindings), 'Esc')
})

test('hints follow the user rebinding', () => {
  assert.equal(shortcutHint('search', { ...bindings, search: 'KeyJ' }), 'Ctrl ⇧ J')
})
