<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'
  import { Check, ChevronDown } from '@lucide/svelte'
  import { t } from './i18n.svelte'

  let {
    value,
    onchange,
  }: {
    /** Current family; an empty string means the system font. */
    value: string
    onchange: (family: string) => void
  } = $props()

  const PLACEHOLDER = 'System font'

  let open = $state(false)
  let query = $state('')
  let text = $state('')
  let families = $state<string[] | null>(null)
  let loading = $state(false)
  let failed = $state(false)
  let root = $state<HTMLDivElement>()
  let list = $state<HTMLUListElement>()
  let request = 0

  // The parent owns the value; the input mirrors it so typing stays fluid.
  $effect(() => { text = value })

  // Free text stays valid: the picker also accepts a family the scan missed.
  let matches = $derived.by(() => {
    const installed = families ?? []
    const current = text.trim()
    const needle = query.trim().toLowerCase()
    const filtered = needle
      ? installed.filter(family => family.toLowerCase().includes(needle))
      : installed.slice(0, 120)
    const custom = current && !needle
      ? []
      : !current || installed.some(family => family === current)
        ? []
        : [current]
    return [...custom, ...filtered].slice(0, 120)
  })

  async function toggle() {
    if (open) {
      open = false
      return
    }
    open = true
    query = ''
    if (families) return
    const token = ++request
    loading = true
    failed = false
    try {
      const result = await invoke<string[]>('terminal_fonts')
      if (token === request) families = result
    } catch {
      if (token === request) failed = true
    } finally {
      if (token === request) loading = false
    }
  }

  function pick(family: string) {
    open = false
    onchange(family)
  }

  function clear() {
    open = false
    onchange('')
  }

  function move(step: number) {
    const index = matches.indexOf(text.trim())
    const next = Math.min(matches.length - 1, Math.max(0, (index === -1 ? 0 : index) + step))
    if (matches[next]) pick(matches[next])
  }
</script>

<svelte:window onpointerdown={event => { if (open && !root?.contains(event.target as Node)) open = false }} />

<div bind:this={root} class="relative">
  <input
    class="w-full rounded-md border border-content/15 bg-panel p-2"
    placeholder={t(PLACEHOLDER)}
    maxlength="80"
    bind:value={text}
    oninput={() => {
      onchange(text)
      if (!open) open = true
      if (!families) void toggle()
    }}
    onfocus={() => { if (!families) void toggle() }}
    onkeydown={event => {
      if (event.key === 'ArrowDown') { event.preventDefault(); open = true; move(1) }
      else if (event.key === 'ArrowUp') { event.preventDefault(); move(-1) }
      else if (event.key === 'Enter') {
        event.preventDefault()
        const exact = matches.find(family => family.toLowerCase() === text.trim().toLowerCase())
        if (open && exact) pick(exact)
        else open = false
      } else if (event.key === 'Escape' && open) {
        event.stopPropagation()
        open = false
      }
    }}
  />
  <button type="button" class="absolute inset-y-0 right-2 my-auto h-fit text-muted" tabindex="-1"
    aria-label={t("Elegir fuente instalada")} onclick={toggle}><ChevronDown size={16} aria-hidden="true" /></button>

  {#if open}
    <ul bind:this={list} class="absolute z-40 mt-1 max-h-64 w-full overflow-y-auto rounded-md border border-content/15 bg-panel p-1 shadow-xl" role="listbox">
      {#if !value.trim()}
        <li><button type="button" class="weft-button weft-button--quiet w-full justify-start" onclick={clear}>
          {t(PLACEHOLDER)}
        </button></li>
      {/if}
      {#if loading}
        <li class="p-2 text-muted" role="status">{t("Cargando…")}</li>
      {:else if failed}
        <li class="p-2 text-muted" role="status">{t("No se encontraron fuentes instaladas.")}</li>
      {:else if matches.length === 0}
        <li class="p-2 text-muted" role="status">{t("Sin resultados")}</li>
      {:else}
        {#each matches as family (family)}
          <li>
            <button type="button" class="flex w-full min-w-0 items-center gap-2 rounded-md px-2 py-1 text-left hover:bg-content/10"
              style:font-family={`'${family.replaceAll("'", '')}', monospace`}
              onclick={() => pick(family)}>
              <span class="truncate">{family}</span>
              {#if family === text.trim()}<Check size={14} class="ml-auto shrink-0 text-accent" aria-hidden="true" />{/if}
            </button>
          </li>
        {/each}
      {/if}
    </ul>
  {/if}
</div>
