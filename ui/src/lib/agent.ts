/**
 * Assistant conversation state and usage aggregation.
 *
 * The Rust host streams agent events over the `agent` channel; this module
 * folds them into a conversation state and turns the persisted usage ledger
 * into totals the usage view shows. Both halves are pure, so they run under
 * Node without a window.
 */

export type AgentEvent =
  | { type: 'started'; provider: string; model: string }
  | { type: 'text'; text: string }
  | {
      type: 'usage'
      input_tokens: number | null
      output_tokens: number | null
      cached_tokens: number | null
      latency_ms: number
      cost_micro_usd: number | null
    }
  | { type: 'tool'; name: string; output: string }
  | { type: 'proposal'; command: string; reason: string }
  | { type: 'done' }
  | { type: 'failed'; message: string }

export type ChatRole = 'user' | 'assistant' | 'tool'

export interface ChatMessage {
  role: ChatRole
  text: string
}

export interface RequestSummary {
  provider: string
  model: string
  input_tokens: number | null
  output_tokens: number | null
  cached_tokens: number | null
  latency_ms: number
  cost_micro_usd: number | null
}

export interface Conversation {
  messages: ChatMessage[]
  /** Text being streamed for the last assistant message. */
  streaming: string
  busy: boolean
  provider: string | null
  model: string | null
  proposal: { command: string; reason: string } | null
  error: string | null
  requests: RequestSummary[]
}

export const emptyConversation = (): Conversation => ({
  messages: [],
  streaming: '',
  busy: false,
  provider: null,
  model: null,
  proposal: null,
  error: null,
  requests: [],
})

/** Folds one host event into the conversation state. */
export function reduceAgentEvent(state: Conversation, event: AgentEvent): Conversation {
  switch (event.type) {
    case 'started':
      return { ...state, busy: true, provider: event.provider, model: event.model, error: null }
    case 'text':
      return { ...state, streaming: state.streaming + event.text }
    case 'usage':
      return {
        ...state,
        messages: state.streaming
          ? [...state.messages, { role: 'assistant', text: state.streaming } as ChatMessage]
          : state.messages,
        streaming: '',
        requests: [
          ...state.requests,
          {
            provider: state.provider ?? '',
            model: state.model ?? '',
            input_tokens: event.input_tokens,
            output_tokens: event.output_tokens,
            cached_tokens: event.cached_tokens,
            latency_ms: event.latency_ms,
            cost_micro_usd: event.cost_micro_usd,
          },
        ],
      }
    case 'tool':
      return {
        ...state,
        messages: [...state.messages, { role: 'tool', text: `${event.name}\n${event.output}` }],
      }
    case 'proposal':
      return { ...state, proposal: { command: event.command, reason: event.reason }, busy: false }
    case 'done':
      return {
        ...state,
        messages: state.streaming
          ? [...state.messages, { role: 'assistant', text: state.streaming } as ChatMessage]
          : state.messages,
        streaming: '',
        busy: false,
        proposal: null,
      }
    case 'failed':
      return {
        ...state,
        messages: state.streaming
          ? [...state.messages, { role: 'assistant', text: state.streaming } as ChatMessage]
          : state.messages,
        streaming: '',
        busy: false,
        error: event.message,
      }
  }
}

/** Adds a user message before sending the prompt. */
export function pushUser(state: Conversation, prompt: string): Conversation {
  return { ...state, messages: [...state.messages, { role: 'user', text: prompt }] }
}

export interface UsageRecord {
  at: number
  provider: string
  model: string
  conversation: string
  project: string
  status: string
  input_tokens: number | null
  output_tokens: number | null
  cached_tokens: number | null
  latency_ms: number
  cost_micro_usd: number | null
}

export type Period = 'today' | '7d' | '30d' | 'all'

const DAY = 86_400

/** First unix second the filter accepts, or `null` for `all`. */
export function periodStart(period: Period, now = Math.floor(Date.now() / 1000)): number | null {
  switch (period) {
    case 'today': {
      const start = new Date(now * 1000)
      start.setUTCHours(0, 0, 0, 0)
      return Math.floor(start.getTime() / 1000)
    }
    case '7d':
      return now - 7 * DAY
    case '30d':
      return now - 30 * DAY
    case 'all':
      return null
  }
}

export interface UsageFilter {
  period: Period
  project: string | null
  model: string | null
}

export function filterUsage(records: UsageRecord[], filter: UsageFilter, now?: number): UsageRecord[] {
  const from = periodStart(filter.period, now)
  return records.filter(
    record =>
      (from === null || record.at >= from) &&
      (filter.project === null || record.project === filter.project) &&
      (filter.model === null || record.model === filter.model),
  )
}

export interface GroupTotal {
  key: string
  requests: number
  input: number | null
  output: number | null
  cost: number | null
  /** Requests whose cost could not be estimated. */
  unknownCost: number
}

const addTokens = (a: number | null, b: number | null) => (a === null && b === null ? null : (a ?? 0) + (b ?? 0))

/** Sums a group of records; unknown states stay unknown instead of becoming zero. */
export function groupTotals(records: UsageRecord[]): Omit<GroupTotal, 'key'> {
  const requests = records.length
  let input: number | null = null
  let output: number | null = null
  let cost: number | null = null
  let unknownCost = 0
  for (const record of records) {
    input = addTokens(input, record.input_tokens)
    output = addTokens(output, record.output_tokens)
    if (record.cost_micro_usd === null) unknownCost += 1
    else cost = (cost ?? 0) + record.cost_micro_usd
  }
  return { requests, input, output, cost, unknownCost }
}

export interface UsageSummary {
  total: Omit<GroupTotal, 'key'>
  byModel: GroupTotal[]
  byProject: GroupTotal[]
}

export function usageSummary(records: UsageRecord[]): UsageSummary {
  const group = (selector: (record: UsageRecord) => string): GroupTotal[] => {
    const buckets = new Map<string, UsageRecord[]>()
    for (const record of records) {
      const key = selector(record) || 'desconocido'
      const bucket = buckets.get(key)
      if (bucket) bucket.push(record)
      else buckets.set(key, [record])
    }
    return [...buckets.entries()]
      .map(([key, bucket]) => ({ key, ...groupTotals(bucket) }))
      .sort((a, b) => b.requests - a.requests)
  }
  return { total: groupTotals(records), byModel: group(record => record.model), byProject: group(record => record.project) }
}

/** Distinct models in the ledger, for the filter select. */
export const usageModels = (records: UsageRecord[]): string[] =>
  [...new Set(records.map(record => record.model))].sort()

/** Distinct projects in the ledger, for the filter select. */
export const usageProjects = (records: UsageRecord[]): string[] =>
  [...new Set(records.map(record => record.project))].filter(Boolean).sort()

/** Micro-US dollars as a human amount; `null` stays an explicit unknown. */
export const formatMicroUsd = (micro: number | null | undefined): string => {
  if (micro === null || micro === undefined) return 'desconocido'
  return `$${(micro / 1_000_000).toLocaleString('es', { maximumFractionDigits: 6 })}`
}

/** Token counts with thousands separators and an explicit unknown state. */
export const formatTokens = (tokens: number | null | undefined): string =>
  tokens === null || tokens === undefined
    ? '—'
    : String(tokens).replace(/\B(?=(\d{3})+(?!\d))/g, '.')
