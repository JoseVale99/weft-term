<script lang="ts">
  import { invoke, isTauri } from '@tauri-apps/api/core'
  import { Bot, CircleAlert, CircleCheck, Trash2 } from '@lucide/svelte'
  import {
    filterUsage,
    formatMicroUsd,
    formatTokens,
    usageModels,
    usageProjects,
    usageSummary,
    type Period,
    type UsageFilter,
    type UsageRecord,
  } from './agent'

  let records = $state<UsageRecord[]>([])
  let error = $state('')
  let notice = $state('')
  let period = $state<Period>('30d')
  let project = $state<string | null>(null)
  let model = $state<string | null>(null)
  let budget = $state<number | null>(null)
  let monthSpent = $state(0)

  const filter = $derived<UsageFilter>({ period, project, model })
  const filtered = $derived(filterUsage(records, filter))
  const summary = $derived(usageSummary(filtered))
  const models = $derived(usageModels(records))
  const projects = $derived(usageProjects(records))
  const budgetRatio = $derived(budget && budget > 0 ? monthSpent / budget : null)
  const budgetExceeded = $derived(budgetRatio !== null && budgetRatio >= 1)

  async function load() {
    if (!isTauri()) return
    try {
      records = await invoke<UsageRecord[]>('agent_usage')
      const info = await invoke<{ monthly_budget: number | null; month_spent: number }>('agent_info')
      budget = info.monthly_budget
      monthSpent = info.month_spent
    } catch (reason) {
      error = String(reason)
    }
  }

  async function clearUsage() {
    error = ''
    try {
      await invoke('agent_usage_clear')
      notice = 'Registro de consumo borrado'
      await load()
    } catch (reason) {
      error = String(reason)
    }
  }

  const periods: { value: Period; label: string }[] = [
    { value: 'today', label: 'Hoy' },
    { value: '7d', label: '7 días' },
    { value: '30d', label: '30 días' },
    { value: 'all', label: 'Todo' },
  ]

  const cell = 'px-3 py-2 text-right tabular-nums'
</script>

<section class="mx-auto w-full max-w-3xl overflow-auto px-8 py-10" aria-label="Consumo de IA">
  <div class="flex flex-wrap items-center justify-between gap-3">
    <h1 class="flex items-center gap-2 text-2xl font-semibold tracking-tight"><Bot size={22} aria-hidden="true" />Consumo de IA</h1>
    <button class="inline-flex items-center gap-2 rounded-lg px-3 py-2 text-muted hover:bg-content/5 disabled:opacity-40" disabled={records.length === 0} onclick={clearUsage}><Trash2 size={15} aria-hidden="true" />Borrar registro</button>
  </div>
  <p class="mt-2 text-muted">Solicitudes registradas localmente: tokens, latencia, estado y coste estimado con las tarifas configuradas.</p>

  {#if error}<div class="mt-4 flex items-center gap-2 text-red-400" role="alert"><CircleAlert size={16} aria-hidden="true" />{error}</div>{/if}
  {#if notice}<div class="mt-4 flex items-center gap-2 text-accent" role="status"><CircleCheck size={16} aria-hidden="true" />{notice}</div>{/if}

  {#if budgetRatio !== null}
    <div class="mt-6 rounded-xl border p-4 {budgetExceeded ? 'border-red-400/30 bg-red-400/10' : 'border-content/10 bg-panel'}" role={budgetExceeded ? 'alert' : undefined}>
      <p class="text-sm font-medium">Presupuesto mensual: {formatMicroUsd(monthSpent)} de {formatMicroUsd(budget)}</p>
      <div class="mt-2 h-2 overflow-hidden rounded-full bg-content/10">
        <div class="h-full rounded-full {budgetExceeded ? 'bg-red-400' : 'bg-accent'}" style={`width:${Math.min(100, (budgetRatio ?? 0) * 100)}%`}></div>
      </div>
      {#if budgetExceeded}
        <p class="mt-2 text-xs text-red-400">Presupuesto del mes agotado. Revisa los filtros o ajusta `monthly_budget` en `config.toml`.</p>
      {:else}
        <p class="mt-2 text-xs text-muted">Gasto acumulado del mes en curso con solicitudes completadas.</p>
      {/if}
    </div>
  {/if}

  <div class="mt-6 flex flex-wrap items-center gap-3">
    <div role="group" aria-label="Período" class="flex rounded-lg border border-content/10 p-1">
      {#each periods as option}
        <button aria-pressed={period === option.value} class={['rounded-md px-3 py-1.5 text-xs', period === option.value ? 'bg-accent/15 text-accent' : 'text-muted hover:text-content']} onclick={() => (period = option.value)}>{option.label}</button>
      {/each}
    </div>
    <label class="text-xs text-muted">Proyecto
      <select class="ml-2 rounded-md border border-content/15 bg-panel p-1.5 text-content" bind:value={project}>
        <option value={null}>Todos</option>
        {#each projects as name}<option value={name}>{name}</option>{/each}
      </select>
    </label>
    <label class="text-xs text-muted">Modelo
      <select class="ml-2 rounded-md border border-content/15 bg-panel p-1.5 text-content" bind:value={model}>
        <option value={null}>Todos</option>
        {#each models as name}<option value={name}>{name}</option>{/each}
      </select>
    </label>
  </div>

  <table class="mt-6 w-full text-sm">
    <caption class="sr-only">Totales de consumo por modelo y por proyecto</caption>
    <thead>
      <tr class="text-xs text-muted">
        <th scope="col" class="px-3 py-2 text-left">Grupo</th>
        <th scope="col" class={cell}>Solicitudes</th>
        <th scope="col" class={cell}>Entrada</th>
        <th scope="col" class={cell}>Salida</th>
        <th scope="col" class={cell}>Coste est.</th>
      </tr>
    </thead>
    <tbody>
      <tr class="border-y border-content/10 font-medium">
        <th scope="row" class="px-3 py-2 text-left">Total</th>
        <td class={cell}>{summary.total.requests}</td>
        <td class={cell}>{formatTokens(summary.total.input)}</td>
        <td class={cell}>{formatTokens(summary.total.output)}</td>
        <td class={cell}>{formatMicroUsd(summary.total.cost)}{summary.total.unknownCost > 0 ? ` · ${summary.total.unknownCost} sin tarifa` : ''}</td>
      </tr>
      {#each summary.byModel as group (group.key)}
        <tr class="border-b border-content/10">
          <th scope="row" class="px-3 py-2 text-left font-normal">Modelo · {group.key}</th>
          <td class={cell}>{group.requests}</td>
          <td class={cell}>{formatTokens(group.input)}</td>
          <td class={cell}>{formatTokens(group.output)}</td>
          <td class={cell}>{formatMicroUsd(group.cost)}{group.unknownCost > 0 ? ' · desconocido' : ''}</td>
        </tr>
      {/each}
      {#each summary.byProject as group (group.key)}
        <tr class="border-b border-content/10">
          <th scope="row" class="px-3 py-2 text-left font-normal">Proyecto · {group.key}</th>
          <td class={cell}>{group.requests}</td>
          <td class={cell}>{formatTokens(group.input)}</td>
          <td class={cell}>{formatTokens(group.output)}</td>
          <td class={cell}>{formatMicroUsd(group.cost)}{group.unknownCost > 0 ? ' · desconocido' : ''}</td>
        </tr>
      {/each}
    </tbody>
  </table>

  <h2 class="mt-8 text-sm font-medium">Solicitudes recientes</h2>
  {#if filtered.length === 0}
    <p class="mt-3 text-muted">Sin solicitudes registradas en este filtro.</p>
  {:else}
    <ul class="mt-3 space-y-2">
      {#each filtered.slice(0, 100) as item (item.at + item.model + item.conversation)}
        <li class="flex flex-wrap items-baseline gap-x-3 gap-y-1 rounded-lg border border-content/10 bg-panel px-3 py-2 text-xs">
          <span class="font-mono">{new Date(item.at * 1000).toLocaleString('es')}</span>
          <span class="font-medium">{item.model}</span>
          <span>{item.provider}</span>
          <span class={item.status === 'ok' ? 'text-green-500' : 'text-red-400'}>{item.status}</span>
          <span>entrada {formatTokens(item.input_tokens)}</span>
          <span>salida {formatTokens(item.output_tokens)}</span>
          {#if item.cached_tokens !== null}<span>caché {formatTokens(item.cached_tokens)}</span>{/if}
          <span>{item.latency_ms} ms</span>
          <span>coste {formatMicroUsd(item.cost_micro_usd)}</span>
          {#if item.project}<span class="truncate text-muted">{item.project}</span>{/if}
        </li>
      {/each}
      {#if filtered.length > 100}
        <li class="text-muted">… {filtered.length - 100} solicitudes más.</li>
      {/if}
    </ul>
  {/if}
</section>
