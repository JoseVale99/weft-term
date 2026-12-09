<script lang="ts">
  import { onMount } from 'svelte'
  import { invoke, isTauri } from '@tauri-apps/api/core'
  import Terminal from './lib/Terminal.svelte'
  import { createTerminal, closeTerminal } from './lib/desktop'

  type Tab = { id: number; title: string; customTitle: string | null; pinned: boolean; exited: boolean }
  type Config = { terminal: { theme: string; font_size: number } }
  const themes = [
    { name: 'weft-dark', label: 'Carbon', surface: '#12151a', panel: '#191e25', text: '#d6d9e0', muted: '#9ba5b5', accent: '#82c3f5' },
    { name: 'weft-midnight', label: 'Midnight', surface: '#080d18', panel: '#121b2c', text: '#e6edfa', muted: '#9baec7', accent: '#9ebcfa' },
    { name: 'weft-forest', label: 'Forest', surface: '#0e1815', panel: '#15251e', text: '#e1eee6', muted: '#9eb8a9', accent: '#a6dcad' },
    { name: 'weft-light', label: 'Paper', surface: '#f5f6f8', panel: '#e8ebf0', text: '#202733', muted: '#59677b', accent: '#255f99' },
  ]
  let tabs = $state<Tab[]>([])
  let active = $state<number | null>(null)
  let view = $state<'terminal' | 'appearance'>('terminal')
  let themeName = $state('weft-dark')
  let fontSize = $state(15)
  let savedTheme = 'weft-dark'
  let savedSize = 15
  let error = $state('')
  let notice = $state('')
  let creating = $state(false)
  let renaming = $state<number | null>(null)
  let newName = $state('')
  let desktop = $state(false)
  const theme = $derived(themes.find(item => item.name === themeName) ?? themes[0])
  const ordered = $derived([...tabs].sort((a, b) => Number(b.pinned) - Number(a.pinned)))
  const current = $derived(tabs.find(tab => tab.id === active))

  onMount(() => {
    desktop = isTauri()
    if (!desktop) return
    let mounted = true
    void invoke<Config>('settings_load').then(config => {
      if (!mounted) return
      themeName = savedTheme = config.terminal.theme
      fontSize = savedSize = config.terminal.font_size
    }).catch(reason => { if (mounted) error = String(reason) })
    void addTab()
    return () => { mounted = false }
  })

  async function addTab() {
    if (!desktop || creating) return
    creating = true
    error = ''
    try {
      const id = await createTerminal(100, 30)
      tabs = [...tabs, { id, title: 'Terminal', customTitle: null, pinned: false, exited: false }]
      active = id
      view = 'terminal'
    } catch (reason) { error = String(reason) }
    finally { creating = false }
  }

  async function closeTab(id: number) {
    try {
      await closeTerminal(id)
      const index = ordered.findIndex(tab => tab.id === id)
      const remaining = ordered.filter(tab => tab.id !== id)
      tabs = tabs.filter(tab => tab.id !== id)
      if (active === id) active = remaining[Math.min(index, remaining.length - 1)]?.id ?? null
    } catch (reason) { error = String(reason) }
  }

  function rename(tab: Tab) {
    newName = tab.customTitle ?? tab.title
    renaming = tab.id
  }

  function saveName(event: SubmitEvent) {
    event.preventDefault()
    const title = [...newName].filter(ch => ch.charCodeAt(0) >= 32 && ch.charCodeAt(0) !== 127).slice(0, 64).join('').trim()
    tabs = tabs.map(tab => tab.id === renaming ? { ...tab, customTitle: title || null } : tab)
    renaming = null
  }

  function updateTitle(id: number, title: string) {
    tabs = tabs.map(tab => tab.id === id ? { ...tab, title: title || 'Terminal' } : tab)
  }

  async function saveAppearance() {
    error = ''
    try {
      await invoke('settings_save', { theme: themeName, fontSize })
      savedTheme = themeName
      savedSize = fontSize
      notice = 'Apariencia guardada'
      view = 'terminal'
    } catch (reason) { error = String(reason) }
  }

  function cancelAppearance() {
    themeName = savedTheme
    fontSize = savedSize
    view = 'terminal'
  }
</script>

<div
  class="flex h-dvh min-h-80 overflow-hidden bg-surface font-sans text-sm text-content"
  style={`--weft-surface:${theme.surface};--weft-panel:${theme.panel};--weft-text:${theme.text};--weft-muted:${theme.muted};--weft-accent:${theme.accent}`}
>
  <aside class="flex w-56 shrink-0 flex-col border-r border-content/10 bg-panel/40 max-sm:w-44" aria-label="Pestañas y navegación">
    <div class="flex h-16 items-center justify-between px-5">
      <span class="text-lg font-semibold tracking-tight">weft<span class="text-accent">.</span></span>
      <button class="rounded-md px-2 py-1 text-xl text-muted hover:bg-content/5 hover:text-content disabled:opacity-40" aria-label="Nueva pestaña" title="Nueva pestaña" disabled={!desktop || creating} onclick={addTab}>+</button>
    </div>
    <div class="px-5 pb-3 text-[11px] font-medium uppercase tracking-widest text-muted">Terminales</div>
    <div class="min-h-0 flex-1 overflow-auto px-2">
      {#each ordered as tab (tab.id)}
        <div class={['group mb-1 rounded-lg border', active === tab.id && view === 'terminal' ? 'border-accent/20 bg-accent/10' : 'border-transparent hover:bg-content/5']}>
          <div class="flex items-center gap-1 px-2 py-2">
            <button class="shrink-0 rounded px-1 text-xs text-muted hover:text-accent" aria-label={tab.pinned ? 'Desfijar pestaña' : 'Fijar pestaña'} onclick={() => tabs = tabs.map(item => item.id === tab.id ? { ...item, pinned: !item.pinned } : item)}>{tab.pinned ? '◆' : '◇'}</button>
            <button class="min-w-0 flex-1 truncate py-1 text-left" title="Doble clic para renombrar" onclick={() => { active = tab.id; view = 'terminal' }} ondblclick={() => rename(tab)}>{tab.customTitle ?? tab.title}</button>
            <button class="rounded px-1 text-muted opacity-0 hover:text-content group-hover:opacity-100 focus:opacity-100" aria-label={`Cerrar ${tab.customTitle ?? tab.title}`} onclick={() => closeTab(tab.id)}>×</button>
          </div>
          {#if tab.exited}<p class="px-5 pb-2 text-xs text-muted">Proceso terminado</p>{/if}
        </div>
      {/each}
    </div>
    <div class="border-t border-content/10 p-3">
      <button class="w-full rounded-lg px-3 py-2.5 text-left text-muted hover:bg-content/5 hover:text-content" onclick={() => { view = 'appearance'; notice = '' }}>Apariencia</button>
      <div class="px-3 pt-3 text-[11px] text-muted">Weft Desktop · 0.1</div>
    </div>
  </aside>

  <main class="flex min-w-0 flex-1 flex-col">
    <header class="flex h-16 shrink-0 items-center justify-between border-b border-content/10 px-6">
      <div class="min-w-0 truncate font-medium">{view === 'appearance' ? 'Apariencia' : (current?.customTitle ?? current?.title ?? 'Terminal')}</div>
      {#if view === 'terminal' && current}
        <button class="ml-4 rounded-md border border-content/10 px-3 py-1.5 text-xs text-muted hover:text-content" onclick={() => rename(current)}>Renombrar</button>
      {/if}
    </header>
    {#if error}<div role="alert" class="border-b border-red-400/20 bg-red-400/10 px-6 py-3 text-red-400">{error}</div>{/if}
    {#if notice}<div role="status" class="px-6 py-2 text-xs text-accent">{notice}</div>{/if}
    {#if view === 'appearance'}
      <section class="mx-auto w-full max-w-3xl overflow-auto px-8 py-10">
        <h1 class="text-2xl font-semibold tracking-tight">Hazlo tuyo</h1>
        <p class="mt-2 text-muted">Colores y tipografía para tu espacio de trabajo.</p>
        <fieldset class="mt-10"><legend class="mb-4 font-medium">Tema</legend>
          <div class="grid grid-cols-2 gap-3 lg:grid-cols-4">
            {#each themes as option}
              <button aria-pressed={themeName === option.name} class={['rounded-xl border p-3 text-left transition-colors', themeName === option.name ? 'border-accent' : 'border-content/10 hover:border-content/30']} onclick={() => themeName = option.name}>
                <span class="mb-3 block rounded-md p-3 font-mono text-xs" style={`background:${option.surface};color:${option.text}`}><span style={`color:${option.accent}`}>~/weft</span><br />$ cargo run</span>
                <span class="text-xs font-medium">{option.label}</span>
              </button>
            {/each}
          </div>
        </fieldset>
        <div class="mt-8 flex items-center justify-between gap-6 border-y border-content/10 py-6">
          <label for="font" class="font-medium">Tamaño de letra</label>
          <div class="flex items-center gap-4"><input id="font" type="range" min="8" max="48" bind:value={fontSize} class="w-32 accent-accent" /><output for="font" class="w-12 text-right text-muted tabular-nums">{fontSize} px</output></div>
        </div>
        <div class="mt-6 overflow-auto rounded-xl border border-content/10 bg-panel p-6 font-mono leading-relaxed" style:font-size={`${fontSize}px`}><span class="text-accent">~/projects</span><span class="text-muted"> $ </span>cargo test<br /><span class="text-muted">Vista previa tipográfica</span></div>
        <div class="mt-8 flex justify-end gap-3"><button class="rounded-lg px-4 py-2 text-muted hover:bg-content/5" onclick={cancelAppearance}>Cancelar</button><button disabled={!desktop} class="rounded-lg bg-accent px-5 py-2 font-medium text-surface disabled:opacity-40" onclick={saveAppearance}>Guardar cambios</button></div>
      </section>
    {:else if active !== null}
      <div class="min-h-0 flex-1 p-3">
        {#key active}
          <Terminal id={active} {fontSize} background={theme.surface} foreground={theme.text} onTitle={title => updateTitle(active!, title)} onExit={() => tabs = tabs.map(tab => tab.id === active ? { ...tab, exited: true } : tab)} />
        {/key}
      </div>
    {:else}
      <section class="flex flex-1 items-center justify-center p-8"><div class="max-w-sm">
        <h1 class="text-2xl font-semibold">Tu espacio, listo para trabajar</h1>
        <p class="mt-3 leading-relaxed text-muted">{desktop ? 'Abre una terminal para empezar una sesión con tu shell.' : 'Abre Weft mediante Tauri para conectar esta interfaz con el motor Rust.'}</p>
        <button disabled={!desktop || creating} class="mt-6 rounded-lg bg-accent px-5 py-2.5 font-medium text-surface disabled:opacity-40" onclick={addTab}>{creating ? 'Abriendo…' : 'Nueva terminal'}</button>
      </div></section>
    {/if}
  </main>
  {#if renaming !== null}
    <div class="fixed inset-0 flex items-center justify-center bg-black/50 p-6">
      <form class="w-full max-w-md rounded-2xl border border-content/15 bg-panel p-6" onsubmit={saveName}>
        <label for="tab-name" class="text-lg font-semibold">Nombre de pestaña</label>
        <input id="tab-name" bind:value={newName} maxlength="128" class="mt-4 w-full rounded-lg border border-content/20 bg-surface px-3 py-2 outline-accent" />
        <p class="mt-2 text-xs text-muted">Un nombre vacío recupera el título del shell.</p>
        <div class="mt-6 flex justify-end gap-3"><button type="button" class="px-3 py-2 text-muted" onclick={() => renaming = null}>Cancelar</button><button class="rounded-lg bg-accent px-4 py-2 text-surface">Guardar</button></div>
      </form>
    </div>
  {/if}
</div>
