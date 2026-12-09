import assert from 'node:assert/strict'
import test from 'node:test'
import {
  emptyConversation,
  filterUsage,
  formatMicroUsd,
  formatTokens,
  periodStart,
  pushUser,
  reduceAgentEvent,
  usageModels,
  usageProjects,
  usageSummary,
  type AgentEvent,
  type UsageRecord,
} from './agent.ts'

const stream = (state: ReturnType<typeof emptyConversation>, events: AgentEvent[]) =>
  events.reduce(reduceAgentEvent, state)

test('a streamed answer accumulates text and closes on done', () => {
  let state = stream(emptyConversation(), [
    { type: 'started', provider: 'openai', model: 'gpt-4.1' },
    { type: 'text', text: 'Ho' },
    { type: 'text', text: 'la' },
    { type: 'done' },
  ])
  assert.equal(state.busy, false)
  assert.deepEqual(state.messages, [{ role: 'assistant', text: 'Hola' }])
  assert.equal(state.streaming, '')
  assert.equal(state.provider, 'openai')
  assert.equal(state.model, 'gpt-4.1')
})

test('usage snapshots become per-request rows with explicit unknowns', () => {
  const state = stream(emptyConversation(), [
    { type: 'started', provider: 'ollama', model: 'llama3' },
    { type: 'text', text: 'parcial' },
    {
      type: 'usage',
      input_tokens: 100,
      output_tokens: null,
      cached_tokens: 75,
      latency_ms: 900,
      cost_micro_usd: null,
    },
    { type: 'text', text: ' y completo' },
    { type: 'done' },
  ])
  assert.deepEqual(state.messages, [{ role: 'assistant', text: 'parcial' }, { role: 'assistant', text: ' y completo' }])
  assert.equal(state.requests.length, 1)
  assert.equal(state.requests[0].input_tokens, 100)
  assert.equal(state.requests[0].output_tokens, null)
  assert.equal(state.requests[0].cost_micro_usd, null)
})

test('tool output and proposals reach the conversation and pause the turn', () => {
  let state = stream(emptyConversation(), [
    { type: 'started', provider: 'openai', model: 'm' },
    { type: 'tool', name: 'list_dir', output: 'src/' },
    { type: 'proposal', command: 'cargo test', reason: 'verificar' },
  ])
  assert.deepEqual(state.messages, [{ role: 'tool', text: 'list_dir\nsrc/' }])
  assert.deepEqual(state.proposal, { command: 'cargo test', reason: 'verificar' })
  state = stream(state, [
    { type: 'started', provider: 'openai', model: 'm' },
    { type: 'text', text: 'listo' },
    { type: 'done' },
  ])
  assert.equal(state.proposal, null)
  assert.equal(state.messages.at(-1)?.text, 'listo')
})

test('failures keep the partial answer and show the reason', () => {
  const state = stream(emptyConversation(), [
    { type: 'started', provider: 'openai', model: 'm' },
    { type: 'text', text: 'parcial' },
    { type: 'failed', message: 'cancelada' },
  ])
  assert.equal(state.busy, false)
  assert.equal(state.error, 'cancelada')
  assert.deepEqual(state.messages, [{ role: 'assistant', text: 'parcial' }])
})

test('the user prompt is part of the visible conversation', () => {
  const state = pushUser(emptyConversation(), 'resume el proyecto')
  assert.deepEqual(state.messages, [{ role: 'user', text: 'resume el proyecto' }])
})

const record = (at: number, overrides: Partial<UsageRecord> = {}): UsageRecord => ({
  at,
  provider: 'openai',
  model: 'gpt-4.1',
  conversation: '1',
  project: '/proyectos/weft',
  status: 'ok',
  input_tokens: 100,
  output_tokens: 50,
  cached_tokens: 0,
  latency_ms: 800,
  cost_micro_usd: 200,
  ...overrides,
})

test('period filters bound the ledger from below and all disables them', () => {
  const now = 1_800_000_000
  assert.equal(periodStart('7d', now), now - 7 * 86_400)
  assert.equal(periodStart('30d', now), now - 30 * 86_400)
  assert.equal(periodStart('all', now), null)
  const midnight = periodStart('today', now)
  assert.equal(midnight, Math.floor(new Date(now * 1000).setUTCHours(0, 0, 0, 0) / 1000))

  const records = [record(now - 100), record(now - 8 * 86_400), record(now - 31 * 86_400)]
  assert.equal(filterUsage(records, { period: '7d', project: null, model: null }, now).length, 1)
  assert.equal(filterUsage(records, { period: '30d', project: null, model: null }, now).length, 2)
  assert.equal(filterUsage(records, { period: 'all', project: null, model: null }, now).length, 3)
  assert.equal(filterUsage(records, { period: 'all', project: '/proyectos/weft', model: null }, now).length, 3)
  assert.equal(filterUsage(records, { period: 'all', project: '/otro', model: null }, now).length, 0)
  assert.equal(filterUsage(records, { period: 'all', project: null, model: 'llama3' }, now).length, 0)
})

test('totals add tokens and keep unknown costs explicit', () => {
  const records = [
    record(1),
    record(2, { model: 'llama3', project: '/otro', cost_micro_usd: null }),
    record(3, { status: 'error', input_tokens: null, output_tokens: null, cost_micro_usd: null }),
  ]
  const summary = usageSummary(records)
  assert.equal(summary.total.requests, 3)
  assert.equal(summary.total.input, 200)
  assert.equal(summary.total.output, 100)
  assert.equal(summary.total.cost, 200)
  assert.equal(summary.total.unknownCost, 2)
  assert.deepEqual(
    summary.byModel.map(group => group.key),
    ['gpt-4.1', 'llama3'],
  )
  assert.equal(summary.byModel[0].requests, 2)
  assert.deepEqual(
    summary.byProject.map(group => group.key),
    ['/proyectos/weft', '/otro'],
  )
})

test('filters and selectors list every distinct value', () => {
  const records = [record(1), record(2, { model: 'llama3' }), record(3, { model: 'llama3', project: '' })]
  assert.deepEqual(usageModels(records), ['gpt-4.1', 'llama3'])
  assert.deepEqual(usageProjects(records), ['/proyectos/weft'])
})

test('amounts show micro-US dollars as dollars and unknowns stay unknown', () => {
  assert.equal(formatMicroUsd(9_000), '$0,009')
  assert.equal(formatMicroUsd(1_234_567), '$1,234567')
  assert.equal(formatMicroUsd(0), '$0')
  assert.equal(formatMicroUsd(null), 'desconocido')
  assert.equal(formatTokens(1_234), '1.234')
  assert.equal(formatTokens(null), '—')
})
