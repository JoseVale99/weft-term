import assert from 'node:assert/strict'
import { test } from 'node:test'
import { themes, createCustomTheme, customPreset, filterThemes, resolveTheme, terminalPalette } from './themes.ts'

function luminance(hex: string): number {
  const values = [1, 3, 5].map(offset => {
    const value = parseInt(hex.slice(offset, offset + 2), 16) / 255
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4
  })
  return values[0] * 0.2126 + values[1] * 0.7152 + values[2] * 0.0722
}

function contrast(a: string, b: string): number {
  const values = [luminance(a), luminance(b)].sort((a, b) => a - b)
  return (values[1] + 0.05) / (values[0] + 0.05)
}

test('presets have unique stable names, valid colors and complete ANSI palettes', () => {
  assert.equal(new Set(themes.map(theme => theme.name)).size, themes.length)
  assert.ok(themes.length >= 40)
  for (const theme of themes) {
    assert.equal(theme.ansi.length, 16)
    for (const color of [theme.surface, theme.panel, theme.text, theme.muted, theme.accent, ...theme.ansi]) {
      assert.match(color, /^#[0-9a-f]{6}$/i)
    }
  }
})

test('all presets keep readable text, muted labels and action colors', () => {
  for (const theme of themes) {
    for (const background of [theme.surface, theme.panel]) {
      assert.ok(contrast(theme.text, background) >= (theme.name.startsWith('heritage-') ? 5.5 : 7), `${theme.name} text`)
      assert.ok(contrast(theme.muted, background) >= 4.5, `${theme.name} muted`)
      assert.ok(contrast(theme.accent, background) >= 4.5, `${theme.name} accent`)
    }
  }
})

test('gallery search and dark/light filters compose', () => {
  assert.equal(filterThemes('  oCeAn ', 'dark')[0]?.name, 'weft-ocean')
  assert.equal(filterThemes('ocean', 'light').length, 0)
  assert.equal(filterThemes('', 'all').length, themes.length)
  assert.ok(filterThemes('', 'light').length >= 3)
  assert.ok(filterThemes('', 'dark').every(theme => theme.kind === 'dark'))
  assert.equal(filterThemes('missing-theme', 'all').length, 0)
})

test('system theme keeps a matching preset and falls back when the mode changes', () => {
  assert.equal(resolveTheme('weft-ocean', true, true).name, 'weft-ocean')
  assert.equal(resolveTheme('weft-ocean', true, false).name, 'weft-light')
  assert.equal(resolveTheme('weft-ocean', false, false).name, 'weft-ocean')
})

test('custom themes keep their ANSI colors and participate in system mode and the gallery', () => {
  const custom = createCustomTheme('Prueba violeta', resolveTheme('weft-dark', false, true))
  custom.normal.red = '#DE0021'
  const preset = customPreset(custom)
  const catalog = [...themes, preset]
  assert.deepEqual(terminalPalette(preset).ansi[1], [222, 0, 33])
  assert.equal(filterThemes('violeta', 'dark', catalog)[0]?.name, custom.name)
  assert.equal(resolveTheme(custom.name, true, true, catalog), preset)
  assert.equal(resolveTheme(custom.name, true, false, catalog).name, 'weft-light')
  assert.equal(resolveTheme(custom.name, false, false, catalog), preset)
})

test('Heritage palettes keep their published terminal colors and can be found by variant', () => {
  const [qir] = filterThemes('Mudhif', 'dark')
  assert.equal(qir?.name, 'heritage-mudhif-qir-dark')
  assert.equal(qir?.surface, '#17140e')
  assert.equal(qir?.ansi[1], '#f07e6e')
  assert.equal(filterThemes('Mudhif', 'light')[0]?.name, 'heritage-mudhif-qasab-light')
  assert.equal(resolveTheme(qir.name, false, true), qir)
})
