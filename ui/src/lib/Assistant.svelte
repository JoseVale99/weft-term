<script lang="ts">
  import { t } from './i18n.svelte'
  import { invoke, isTauri } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { untrack } from 'svelte'
  import ConnectionTest from './ConnectionTest.svelte'
  import { Bot, CircleAlert, User } from '@lucide/svelte'
  import {
    emptyConversation,
    formatMicroUsd,
    formatTokens,
    pushUser,
    reduceAgentEvent,
    type AgentEvent,
    type Conversation,
  } from './agent'

  let {
    project,
    terminal,
    recent,
    visible,
    onSettings,
  }: {
    project: string | null
    terminal: number | null
    recent: string[]
    visible: boolean
    onSettings: () => void
  } = $props()

  let conversation = $state<Conversation>(emptyConversation())
  let prompt = $state('')
  let turnId = $state<number | null>(null)
  let error = $state('')
  let ready = $state(false)
  let connection = $state<{ provider: string | null; model: string | null }>()
  let starting = false
  let early: (AgentEvent & { turn: number })[] = []

  $effect(() => {
    if (!visible || !isTauri()) return
    let live = true
    connection = undefined
    invoke<{ provider: string | null; model: string | null }>('agent_info').then(info => {
      if (live) connection = info
    }).catch(reason => { if (live) error = String(reason) })
    return () => { live = false }
  })
  let scroll: HTMLDivElement | null = null

  $effect(() => {
    if (!isTauri()) return
    let unlisten: UnlistenFn | undefined
    let disposed = false
    void listen<AgentEvent & { turn: number }>('agent', event => {
      if (disposed) return
      const payload = event.payload
      if (starting) early.push(payload)
      else if (payload.turn === turnId) conversation = reduceAgentEvent(conversation, payload)
    }).then(stop => {
      if (disposed) stop()
      else { unlisten = stop; ready = true }
    }).catch(reason => { if (!disposed) error = String(reason) })
    return () => {
      disposed = true
      unlisten?.()
    }
  })

  // Keep the newest message visible while the answer streams.
  $effect(() => {
    void conversation.messages.length
    void conversation.streaming
    untrack(() => scroll?.scrollTo({ top: scroll.scrollHeight }))
  })

  async function send(event: SubmitEvent) {
    event.preventDefault()
    const text = prompt.trim()
    if (!text || !ready || conversation.busy || conversation.proposal) return
    prompt = ''
    error = ''
    conversation = { ...pushUser(conversation, text), busy: true, error: null }
    starting = true
    early = []
    try {
      turnId = await invoke<number>('agent_prompt', {
        id: turnId,
        prompt: text,
        project,
        terminal,
        recent,
        scrollback: '',
      })
      for (const event of early) {
        if (event.turn === turnId) conversation = reduceAgentEvent(conversation, event)
      }
    } catch (reason) {
      conversation = { ...conversation, busy: false }
      error = String(reason)
    } finally {
      starting = false
      early = []
    }
  }

  async function cancel() {
    if (turnId === null) return
    try {
      await invoke('agent_cancel', { id: turnId })
    } catch (reason) {
      error = String(reason)
    }
  }

  async function retry() {
    if (turnId === null || conversation.busy || conversation.proposal) return
    conversation = { ...conversation, busy: true, error: null }
    error = ''
    try {
      await invoke('agent_retry', { id: turnId })
    } catch (reason) {
      conversation = { ...conversation, busy: false }
      error = String(reason)
    }
  }

  async function decide(approve: boolean) {
    if (turnId === null) return
    const proposal = conversation.proposal
    if (!proposal || conversation.busy) return
    conversation = { ...conversation, proposal: null, busy: true }
    try {
      await invoke('agent_decision', { id: turnId, approve })
    } catch (reason) {
      conversation = { ...conversation, proposal, busy: false }
      error = String(reason)
    }
  }

  const roleLabel = (role: string) => (role === 'user' ? 'Tú' : role === 'tool' ? 'Herramienta' : 'Weft')
</script>

<section class="mx-auto flex h-full w-full max-w-3xl flex-col px-8 py-6" aria-label={t("Asistente")}>
  <header class="grid gap-3 border-b border-content/10 pb-4">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div>
        <h1 class="flex items-center gap-2 text-lg font-semibold"><Bot size={18} aria-hidden="true" />{t("Asistente")}</h1>
        <p class="text-xs text-muted">
          {#if connection?.model}{connection.provider ?? 'openai'} · <code>{connection.model}</code>
          {:else}{t("Modelo sin configurar")}{/if}
        </p>
      </div>
      <button class="weft-button" onclick={onSettings}>{t("Configurar proveedor")}</button>
    </div>
    {#if visible}<ConnectionTest disabled={!ready || !connection?.model || conversation.busy} />{/if}
  </header>
  <div bind:this={scroll} class="flex min-h-0 flex-1 flex-col-reverse overflow-auto py-4">
    <div class="flex flex-col gap-4">
      {#each conversation.messages as message, index (index)}
        <article class={['flex gap-3', message.role === 'user' && 'flex-row-reverse']}>
          <span
            class={['mt-0.5 grid h-7 w-7 shrink-0 place-items-center rounded-lg', message.role === 'user' ? 'bg-accent/15 text-accent' : 'bg-content/5 text-muted']}
            aria-hidden="true"
          >
            {#if message.role === 'user'}<User size={14} />{:else}<Bot size={14} />{/if}
          </span>
          <div class="min-w-0 max-w-[80%]">
            <header class="mb-1 flex items-center gap-2 text-[11px] font-medium uppercase tracking-wider text-muted">
              {t(roleLabel(message.role))}
            </header>
            <p class={['whitespace-pre-wrap rounded-xl px-3 py-2 leading-relaxed', message.role === 'user' ? 'bg-accent/10' : 'bg-content/5']}>{message.text}</p>
          </div>
        </article>
      {/each}
      {#if conversation.streaming}
        <article class="flex gap-3">
          <span class="mt-0.5 grid h-7 w-7 shrink-0 place-items-center rounded-lg bg-content/5 text-muted" aria-hidden="true"><Bot size={14} /></span>
          <p class="min-w-0 max-w-[80%] whitespace-pre-wrap rounded-xl bg-content/5 px-3 py-2 leading-relaxed">{conversation.streaming}</p>
        </article>
      {/if}
      {#if conversation.busy}
        <p class="ml-10 w-fit rounded-md bg-accent/10 px-3 py-1 text-xs text-accent" role="status">{conversation.streaming ? 'Escribiendo…' : t("Esperando al proveedor…")}</p>
      {/if}
      {#if conversation.proposal}
        <div class="ml-10 rounded-xl border border-amber-500/40 bg-amber-500/5 p-4">
          <p class="text-xs font-medium uppercase tracking-wider text-amber-500">{t("Orden pendiente de aprobación")}</p>
          {#if conversation.proposal.reason}
            <p class="mt-1 text-xs text-muted">{conversation.proposal.reason}</p>
          {/if}
          <code class="mt-2 block rounded-lg bg-surface px-3 py-2 font-mono text-sm">{conversation.proposal.command}</code>
          <p class="mt-2 text-xs text-muted">
            {terminal === null ? t("No hay terminal activa: aprueba y ejecútala tú.") : t("Se ejecutará en la terminal activa.")}
          </p>
          <div class="mt-3 flex gap-2">
            <button class="weft-button weft-button--primary" onclick={() => decide(true)}>{t("Aprobar")}</button>
            <button class="weft-button weft-button--quiet" onclick={() => decide(false)}>{t("Rechazar")}</button>
          </div>
        </div>
      {/if}
      {#if conversation.error}
        <p class="flex items-center gap-2 rounded-xl border border-red-400/20 bg-red-400/10 px-3 py-2 text-red-400" role="alert"><CircleAlert size={15} aria-hidden="true" />{t(conversation.error)}</p>
      {/if}
      {#if conversation.requests.length > 0}
        <details class="ml-10 text-xs text-muted">
          <summary class="cursor-pointer select-none">{t("Solicitudes de esta conversación")}</summary>
          <ul class="mt-2 space-y-1">
            {#each conversation.requests as request}
              <li class="flex flex-wrap gap-x-3 rounded-lg bg-content/5 px-2 py-1">
                <span>{request.model}</span>
                <span>{t("entrada")} {formatTokens(request.input_tokens)}</span>
                <span>{t("salida")} {formatTokens(request.output_tokens)}</span>
                <span>{request.latency_ms} ms</span>
                <span>{t("coste")} {formatMicroUsd(request.cost_micro_usd)}</span>
              </li>
            {/each}
          </ul>
        </details>
      {/if}
    </div>
  </div>
  {#if error}<p class="pb-2 text-xs text-red-400" role="alert">{t(error)}</p>{/if}
  <form class="flex items-end gap-2 border-t border-content/10 pt-4" onsubmit={send}>
    <textarea
      class="max-h-40 min-h-11 flex-1 resize-y rounded-xl border border-content/15 bg-panel px-3 py-2 text-sm outline-accent placeholder:text-muted"
      placeholder={conversation.busy ? 'Espera la respuesta…' : 'Pregunta sobre el proyecto…'}
      bind:value={prompt}
      rows="1"
      aria-label={t("Mensaje para el asistente")}
      onkeydown={event => {
        if (event.key === 'Enter' && !event.shiftKey) {
          event.preventDefault()
          event.currentTarget.form?.requestSubmit()
        }
      }}
    ></textarea>
    {#if conversation.busy}
      <button type="button" class="weft-button" onclick={cancel}>{t("Detener")}</button>
    {:else}
      <button class="weft-button weft-button--primary" disabled={!ready || !prompt.trim() || !!conversation.proposal}>{t("Enviar")}</button>
    {/if}
    {#if !conversation.busy && !conversation.proposal && !!(conversation.error || error) && turnId !== null}
      <button type="button" class="weft-button" onclick={retry}>{t("Reintentar")}</button>
    {/if}
  </form>
</section>
