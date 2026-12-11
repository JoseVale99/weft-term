<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'
  import { Check, FolderOpen, GitBranch, Hexagon } from '@lucide/svelte'
  import { t } from './i18n.svelte'
  import { executeCommand } from './desktop'

  type Kind = 'directory' | 'branch' | 'node'
  type Choice = { label: string; command: string }

  let { id, cwd, branch, nodeVersion, showDirectory, showBranch, showNode, run }: {
    id: number
    cwd: string | null
    branch?: string
    /** Active Node version shown by the shell prompt, used to mark the picker. */
    nodeVersion?: string | null
    showDirectory: boolean
    showBranch: boolean
    showNode: boolean
    run: (keys: string[]) => void
  } = $props()

  let menu = $state<Kind | null>(null)
  let query = $state('')
  let choices = $state<Choice[]>([])
  let loading = $state(false)
  let failed = $state(false)
  let anchor: HTMLButtonElement | undefined
  let wrapper: HTMLDivElement
  let request = 0
  let matches = $derived(choices.filter(choice => choice.label.toLowerCase().includes(query.trim().toLowerCase())).slice(0, 250))

  const titles: Record<Kind, string> = {
    directory: 'Buscar carpetas',
    branch: 'Buscar ramas locales',
    node: 'Versión de Node',
  }
  const sections: Record<Kind, string> = {
    directory: 'Carpetas',
    branch: 'Ramas',
    node: 'Instaladas',
  }
  // The menu is anchored to its own pill, not to the bar's edge.
  const alignment: Record<Kind, string> = {
    directory: 'left-0',
    branch: 'left-0',
    node: 'right-0',
  }

  const focusOnMount = (node: HTMLElement) => { queueMicrotask(() => node.focus()) }

  function close(restoreFocus = false) {
    request += 1
    menu = null
    if (restoreFocus) anchor?.focus()
  }

  async function open(kind: Kind, button: HTMLButtonElement) {
    if (menu === kind) {
      close()
      return
    }
    anchor = button
    const token = ++request
    menu = kind
    query = ''
    choices = []
    loading = true
    failed = false
    try {
      const result = await invoke<Choice[]>('prompt_choices', { id, kind })
      if (token === request) choices = result
    } catch {
      if (token === request) failed = true
    } finally {
      if (token === request) loading = false
    }
  }

  /** Picking a choice executes it at once; no review step in the terminal. */
  function choose(choice: Choice) {
    close()
    run(executeCommand(choice.command, false))
  }

  function menuRow(choice: Choice, current: string | null) {
    return `flex w-full min-w-0 items-center gap-2 rounded-md px-2 py-1 text-left transition-colors hover:bg-content/10 ${choice.label === current ? 'bg-accent/15 text-accent' : ''}`
  }
</script>

<svelte:window onpointerdown={event => { if (menu && !wrapper.contains(event.target as Node)) close() }}
  onkeydown={event => {
    if (event.key === 'Escape' && menu) {
      event.stopPropagation()
      close(true)
    }
    if (event.key === 'Enter' && menu && matches[0]) {
      event.stopPropagation()
      choose(matches[0])
    }
  }} />

{#snippet choiceMenu(kind: Kind, current: string | null)}
  <div class="absolute {alignment[kind]} bottom-full z-30 mb-1 w-72 max-w-[calc(100vw-2rem)] rounded-lg border border-content/15 bg-panel p-1 shadow-xl"
    role="group" aria-label={t(titles[kind])}>
    {#if kind !== 'node'}
      <input use:focusOnMount value={query} class="settings-input mx-1 mt-1 w-[calc(100%-0.5rem)]"
        placeholder={t(titles[kind])} aria-label={t(titles[kind])}
        oninput={event => { query = event.currentTarget.value }}
        onkeydown={event => { if (event.key === 'Enter') event.preventDefault() }} />
    {/if}
    <p class="px-2 pt-2 pb-1 text-[11px] tracking-wide text-muted" role="status">{t(sections[kind])}</p>
    <div class="max-h-52 overflow-y-auto pb-1">
      {#if loading}
        <p class="px-2 py-1.5 text-muted" role="status">{t("Cargando…")}</p>
      {:else if failed}
        <p class="px-2 py-1.5 text-muted" role="status">{t("No se pudieron cargar las opciones.")}</p>
      {:else if matches.length === 0}
        <p class="px-2 py-1.5 text-muted" role="status">{t(kind === 'node' && !query ? "No se encontraron versiones instaladas con NVM." : "Sin resultados")}</p>
      {:else}
        {#each matches as choice (choice.command)}
          <button type="button" class={menuRow(choice, current)}
            title={`${t("Se ejecuta al elegirla:")} ${choice.command}`}
            onclick={() => choose(choice)}>
            <span class="flex w-3.5 shrink-0 justify-center" aria-hidden="true">
              {#if choice.label === current}<Check size={14} />{/if}
            </span>
            <span class="truncate">{choice.label}</span>
          </button>
        {/each}
      {/if}
    </div>
  </div>
{/snippet}

<div bind:this={wrapper} class="relative flex shrink-0 flex-wrap items-center gap-1.5 border-t border-content/10 bg-surface px-2 py-1.5 font-mono text-xs">
  {#if showDirectory && cwd}
    <div class="relative min-w-0">
      <button type="button" class="weft-pill" title={cwd} aria-expanded={menu === 'directory'}
        onclick={event => void open('directory', event.currentTarget)}>
        <FolderOpen size={13} class="shrink-0 text-content/70" aria-hidden="true" /><span class="truncate">{cwd}</span>
      </button>
      {#if menu === 'directory'}{@render choiceMenu('directory', null)}{/if}
    </div>
  {/if}
  {#if showBranch && branch}
    <div class="relative shrink-0">
      <button type="button" class="weft-pill text-green-400" title={branch} aria-expanded={menu === 'branch'}
        onclick={event => void open('branch', event.currentTarget)}>
        <GitBranch size={13} class="shrink-0" aria-hidden="true" /><span class="truncate">{branch}</span>
      </button>
      {#if menu === 'branch'}{@render choiceMenu('branch', null)}{/if}
    </div>
  {/if}
  {#if showNode && nodeVersion}
    <div class="relative shrink-0">
      <button type="button" class="weft-pill text-green-400" title={t("Versión de Node")} aria-expanded={menu === 'node'}
        onclick={event => void open('node', event.currentTarget)}>
        <Hexagon size={13} class="shrink-0" aria-hidden="true" /><span class="truncate">{nodeVersion}</span>
      </button>
      {#if menu === 'node'}{@render choiceMenu('node', nodeVersion)}{/if}
    </div>
  {/if}
</div>
