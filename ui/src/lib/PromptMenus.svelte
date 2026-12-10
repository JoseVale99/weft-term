<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'
  import { tick } from 'svelte'
  import { FolderOpen, GitBranch, Hexagon } from '@lucide/svelte'
  import { t } from './i18n.svelte'

  type Kind = 'directory' | 'branch' | 'node'
  type Choice = { label: string; command: string }

  let { id, cwd, branch, showDirectory, showBranch, showNode, insert }: {
    id: number
    cwd: string | null
    branch?: string
    showDirectory: boolean
    showBranch: boolean
    showNode: boolean
    insert: (text: string) => void
  } = $props()

  let menu = $state<Kind | null>(null)
  let query = $state('')
  let choices = $state<Choice[]>([])
  let loading = $state(false)
  let failed = $state(false)
  let search = $state<HTMLInputElement>()
  let anchor: HTMLButtonElement | undefined
  let wrapper: HTMLDivElement
  let request = 0
  let matches = $derived(choices.filter(choice => choice.label.toLowerCase().includes(query.trim().toLowerCase())).slice(0, 250))

  const titles: Record<Kind, string> = {
    directory: 'Buscar carpetas',
    branch: 'Buscar ramas locales',
    node: 'Buscar versiones instaladas de Node',
  }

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
    await tick()
    if (token !== request) return
    search?.focus()
    try {
      const result = await invoke<Choice[]>('prompt_choices', { id, kind })
      if (token === request) choices = result
    } catch {
      if (token === request) failed = true
    } finally {
      if (token === request) loading = false
    }
  }

  function choose(choice: Choice) {
    close()
    insert(choice.command)
  }
</script>

<svelte:window onpointerdown={event => { if (menu && !wrapper.contains(event.target as Node)) close() }}
  onkeydown={event => {
    if (event.key === 'Escape' && menu) {
      event.stopPropagation()
      close(true)
    }
  }} />

<div bind:this={wrapper} class="relative flex shrink-0 items-center gap-1 border-t border-content/10 bg-surface px-2 py-1 font-mono text-xs">
  {#if showDirectory && cwd}
    <button type="button" class="weft-button weft-button--quiet min-w-0" title={cwd} aria-expanded={menu === 'directory'}
      onclick={event => void open('directory', event.currentTarget)}>
      <FolderOpen size={14} class="shrink-0 text-accent" aria-hidden="true" /><span class="truncate">{cwd}</span>
    </button>
  {/if}
  {#if showBranch && branch}
    <button type="button" class="weft-button weft-button--quiet min-w-0 max-w-44" title={branch} aria-expanded={menu === 'branch'}
      onclick={event => void open('branch', event.currentTarget)}>
      <GitBranch size={14} class="shrink-0 text-accent" aria-hidden="true" /><span class="truncate">{branch}</span>
    </button>
  {/if}
  {#if showNode}
    <button type="button" class="weft-button weft-button--quiet shrink-0" aria-expanded={menu === 'node'}
      onclick={event => void open('node', event.currentTarget)}>
      <Hexagon size={14} class="text-accent" aria-hidden="true" />Node
    </button>
  {/if}

  {#if menu}
    <div class="absolute bottom-full left-2 z-30 mb-1 w-80 max-w-[calc(100%-1rem)] rounded-lg border border-content/20 bg-panel p-2 shadow-lg"
      role="group" aria-label={t(titles[menu])}>
      <input bind:this={search} bind:value={query} class="settings-input w-full" placeholder={t(titles[menu])} aria-label={t(titles[menu])}
        onkeydown={event => {
          if (event.key === 'Enter' && matches[0]) {
            event.preventDefault()
            choose(matches[0])
          }
        }} />
      <div class="mt-1 max-h-52 overflow-y-auto">
        {#if loading}
          <p class="p-2 text-muted" role="status">{t("Cargando…")}</p>
        {:else if failed}
          <p class="p-2 text-muted" role="status">{t("No se pudieron cargar las opciones.")}</p>
        {:else if matches.length === 0}
          <p class="p-2 text-muted" role="status">{t(menu === 'node' && !query ? "No se encontraron versiones instaladas con NVM." : "Sin resultados")}</p>
        {:else}
          {#each matches as choice (choice.command)}
            <button type="button" class="weft-button weft-button--quiet w-full min-w-0 justify-start" title={choice.command}
              onclick={() => choose(choice)}><span class="truncate">{choice.label}</span></button>
          {/each}
        {/if}
      </div>
      {#if matches.length > 0}
        <p class="border-t border-content/10 px-1 pt-2 text-muted">{t("La opción prepara un comando. Pulsa Enter en la terminal para ejecutarlo.")}</p>
      {/if}
    </div>
  {/if}
</div>
