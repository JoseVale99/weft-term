<script lang="ts">
  import { tick } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { ArrowUp, FileText, Folder, RefreshCw, X } from '@lucide/svelte'

  type Mode = 'files' | 'blocks' | 'search'
  type Root = { id: number; root: string }
  type Entry = { path: string; directory: boolean }
  type Listing = Root & { entries: Entry[]; limited: boolean }
  type Block = {
    id: number; pane: number; command: string; cwd: string; output: string
    exit_code: number | null; running: boolean; interrupted: boolean
  }

  let { mode, open, focused, roots, focusRequest, onClose, onPane, onMode }: {
    mode: Mode; open: boolean; focused: number; roots: number[]; focusRequest: number
    onClose: () => void; onPane: (id: number) => void; onMode: (mode: Mode) => void
  } = $props()

  const titles = { files: 'Explorador', blocks: 'Bloques', search: 'Buscar en el espacio' }
  let directories = $state<Root[]>([])
  let selectedRoot = $state<number | null>(null)
  let directory = $state('')
  let queries = $state({ blocks: '', search: '' })
  const query = $derived(mode === 'files' ? '' : queries[mode])
  let results = $state<HTMLDivElement>()
  const scrollPositions = { files: 0, blocks: 0, search: 0 }
  let lastFocusRequest = -1
  let searchField = $state<HTMLInputElement>()
  let blocks = $state<Block[]>([])
  let listings = $state<Listing[]>([])
  let file = $state<{ root: number; path: string; contents: string | null } | null>(null)
  let error = $state('')
  let fileError = $state('')
  let pending = $state(false)
  let refresh = $state(0)
  let previewRequest = 0
  const root = $derived(selectedRoot ?? directories[0]?.id)
  const scope = $derived(roots.join(','))
  const available = $derived(directories.find(item => item.id === root))
  const basename = (path: string) => path.split(/[\\/]/).at(-1) ?? path

  $effect(() => {
    if (!open || focusRequest === lastFocusRequest) return
    lastFocusRequest = focusRequest
    if (mode !== 'files') void tick().then(() => { if (open) searchField?.focus() })
  })

  $effect(() => {
    if (!open) return
    const ids = scope.split(',').filter(Boolean).map(Number)
    let live = true
    invoke<Root[]>('project_roots', { ids }).then(result => {
      if (!live) return
      directories = result
      if (!result.some(item => item.id === selectedRoot)) {
        selectedRoot = result[0]?.id ?? null
        directory = ''
        file = null
      }
    }).catch(reason => { if (live) error = String(reason) })
    return () => { live = false }
  })

  $effect(() => {
    if (!open) return
    const currentMode = mode
    const search = query.trim()
    const pane = focused
    const ids = scope.split(',').filter(Boolean).map(Number)
    const sources = currentMode === 'search' ? directories.map(item => item.id) : root === undefined ? [] : [root]
    const path = currentMode === 'files' ? directory : ''
    const version = refresh
    let live = true
    let update: ReturnType<typeof setTimeout> | undefined
    pending = currentMode !== 'search' || search !== ''
    error = ''
    blocks = []
    listings = []
    const debounce = setTimeout(async () => {
      if (currentMode === 'search' && !search) return
      async function loadBlocks() {
        if (currentMode === 'files') return
        const result = await invoke<Block[]>('terminal_blocks', {
          ids: currentMode === 'blocks' ? [pane] : ids, query: search,
        })
        if (live) blocks = result
      }
      try {
        await Promise.all([
          loadBlocks(),
          currentMode === 'blocks' ? Promise.resolve() : Promise.all(sources.map(id =>
            invoke<Listing>('project_list', { id, path, query: currentMode === 'search' ? search : '' })
          )).then(result => { if (live) listings = result }),
        ])
        if (currentMode === 'blocks' && live && refresh === version) {
          const poll = async () => {
            try { await loadBlocks() }
            catch (reason) { if (live) error = String(reason) }
            if (live) update = setTimeout(poll, 800)
          }
          update = setTimeout(poll, 800)
        }
      } catch (reason) { if (live) error = String(reason) }
      finally { if (live) pending = false }
    }, search ? 180 : 0)
    return () => {
      live = false
      clearTimeout(debounce)
      clearTimeout(update)
    }
  })

  $effect(() => {
    const target = results
    const shownMode = mode
    if (!open || pending || !target) return
    void tick().then(() => {
      if (open && mode === shownMode) target.scrollTop = scrollPositions[shownMode]
    })
  })

  function openEntry(id: number, entry: Entry) {
    if (entry.directory) {
      selectedRoot = id
      directory = entry.path
      file = null
      onMode('files')
      return
    }
    const request = ++previewRequest
    file = { root: id, path: entry.path, contents: null }
    fileError = ''
    void invoke<string>('project_preview', { id, path: entry.path }).then(contents => {
      if (request === previewRequest && file) file = { ...file, contents }
    }).catch(reason => { if (request === previewRequest && file) fileError = String(reason) })
  }

  async function copy(text: string) {
    try { await navigator.clipboard.writeText(text) }
    catch (reason) { error = String(reason) }
  }

  function status(block: Block) {
    if (block.running) return 'En ejecución'
    if (block.interrupted) return 'Interrumpido'
    if (block.exit_code === null) return 'Sin código de salida'
    return block.exit_code === 0 ? 'Correcto' : `Salida ${block.exit_code}`
  }
</script>

<aside id="project-tools" hidden={!open} data-wide={mode !== 'files' || file !== null} aria-label={titles[mode]} class="project-tools w-60 shrink-0 data-[wide=true]:w-72 flex-col border-l border-content/10 bg-panel max-lg:absolute max-lg:inset-y-0 max-lg:right-0 max-lg:z-10 max-lg:max-w-full">
  <header class="flex items-center justify-between gap-2 border-b border-content/10 p-3">
    <h2 class="font-medium">{titles[mode]}</h2>
    <div class="flex gap-1">
      <button class="rounded p-1.5 hover:bg-content/10" aria-label="Actualizar" onclick={() => refresh += 1}><RefreshCw size={15} aria-hidden="true" /></button>
      <button class="rounded p-1.5 hover:bg-content/10" aria-label="Cerrar herramientas" onclick={onClose}><X size={16} aria-hidden="true" /></button>
    </div>
  </header>
  <div class="mx-3 mt-3 flex gap-1 rounded-lg border border-content/15 bg-surface p-1" role="group" aria-label="Herramientas del panel derecho">
    {#each [{ key: 'files', label: 'Archivos' }, { key: 'blocks', label: 'Bloques' }, { key: 'search', label: 'Buscar' }] as const as tool}
      <button class="tool-switch flex-1 rounded px-2 py-1.5 text-xs" aria-pressed={mode === tool.key} onclick={() => onMode(tool.key)}>{tool.label}</button>
    {/each}
  </div>
  {#if mode === 'files'}
    <div class="grid gap-2 border-b border-content/10 p-3">
      {#if directories.length > 1}
        <label class="grid gap-1 text-xs">Carpeta de proyecto
          <select class="min-w-0 rounded border border-content/15 bg-surface p-1.5" bind:value={selectedRoot}
            onchange={() => { directory = ''; file = null }}>
            {#each directories as item}<option value={item.id}>{item.root}</option>{/each}
          </select>
        </label>
      {/if}
      <div class="flex min-w-0 items-center gap-2">
        <button class="rounded p-1.5 hover:bg-content/10 disabled:opacity-40" aria-label="Subir a la carpeta superior"
          disabled={!directory} onclick={() => { directory = directory.replace(/(^|[\\/])[^\\/]+$/, ''); file = null }}><ArrowUp size={15} aria-hidden="true" /></button>
        <span class="truncate font-mono text-xs text-muted" title={directory || available?.root}>{directory || available?.root}</span>
      </div>
    </div>
  {:else}
    <div class="p-3">
      <input type="search" class="w-full rounded-lg border border-content/15 bg-surface px-3 py-2" maxlength="240"
        aria-label={mode === 'search' ? 'Buscar archivos y bloques' : 'Buscar bloques'}
        placeholder={mode === 'search' ? 'Nombres de archivos y bloques…' : 'Comando o salida…'} bind:this={searchField} value={query} oninput={event => queries[mode] = event.currentTarget.value}
        onkeydown={event => { if (event.key === 'Escape' && !event.isComposing) onClose() }} />
    </div>
  {/if}
  <div bind:this={results} onscroll={event => { if (!pending && open) scrollPositions[mode] = event.currentTarget.scrollTop }} class="min-h-0 flex-1 space-y-3 overflow-auto p-3">
    {#if error}<p role="alert" class="text-sm break-words text-red-400">{error}</p>{/if}
    {#if pending}<p role="status" class="text-sm text-muted">Cargando…</p>{/if}
    {#if file}
      <section class="rounded border border-content/10 bg-surface p-2">
        <div class="flex items-center justify-between gap-2">
          <h3 class="min-w-0 truncate text-sm" title={file.path}>{basename(file.path)}</h3>
          <button class="rounded p-1 hover:bg-content/10" aria-label="Cerrar vista previa" onclick={() => { previewRequest += 1; file = null }}><X size={14} aria-hidden="true" /></button>
        </div>
        {#if fileError}<p role="alert" class="text-red-400">{fileError}</p>
        {:else if file.contents !== null}<pre class="max-h-64 overflow-auto text-xs whitespace-pre-wrap break-words">{file.contents}</pre>
        {:else}<p role="status" class="text-muted">Cargando archivo…</p>{/if}
      </section>
    {/if}
    {#if mode !== 'blocks'}
      {#each listings as listing (listing.id)}
        {#if mode === 'search' && listing.entries.length}
          <h3 class="truncate font-medium" title={listing.root}>Archivos · {listing.root}</h3>
        {/if}
        {#each listing.entries as entry (entry.path)}
          <button class={['flex w-full items-center gap-2 rounded px-2 py-1 text-left font-mono hover:bg-content/5', entry.directory && 'font-semibold', file?.root === listing.id && file?.path === entry.path && 'bg-accent/15 text-accent']}
            title={entry.path} onclick={() => openEntry(listing.id, entry)}>
            {#if entry.directory}<Folder size={15} class="shrink-0 text-accent" aria-hidden="true" />
            {:else}<FileText size={15} class="shrink-0 text-muted" aria-hidden="true" />{/if}
            <span class="truncate">{mode === 'files' ? basename(entry.path) : entry.path}</span>
          </button>
        {/each}
        {#if listing.limited}<p class="text-xs text-muted">Se alcanzó el límite de resultados de esta carpeta.</p>{/if}
      {/each}
    {/if}
    {#if mode === 'search' && blocks.length}<h3 class="font-medium">Bloques</h3>{/if}
    {#each blocks as block (`${block.pane}:${block.id}`)}
      <details class="rounded-md border border-content/10 bg-surface">
        <summary class="cursor-pointer px-3 py-2 break-words">
          <span class="font-mono text-xs">{block.command || 'Comando sin nombre'}</span>
          <span class={['block text-xs', block.interrupted || block.exit_code ? 'text-red-400' : block.exit_code === 0 ? 'text-accent' : 'text-muted']}>{status(block)}</span>
        </summary>
        <div class="grid gap-2 border-t border-content/10 p-2">
          {#if block.cwd}<p class="font-mono text-xs break-words text-muted">{block.cwd}</p>{/if}
          {#if block.output}<pre class="max-h-60 overflow-auto font-mono text-xs whitespace-pre-wrap break-words">{block.output}</pre>{/if}
          <div class="flex flex-wrap gap-2 text-xs">
            {#if block.command}<button class="rounded border border-content/15 p-1 hover:text-accent" onclick={() => copy(block.command)}>Copiar comando</button>{/if}
            {#if block.output}<button class="rounded border border-content/15 p-1 hover:text-accent" onclick={() => copy(block.output)}>Copiar salida</button>{/if}
            <button class="rounded border border-content/15 p-1 hover:text-accent" onclick={() => onPane(block.pane)}>Ir al panel</button>
          </div>
        </div>
      </details>
    {/each}
    {#if !pending && !error && !blocks.length && !listings.some(listing => listing.entries.length)}
      {#if mode === 'files'}<p class="text-sm text-muted">Carpeta vacía.</p>
      {:else if query.trim()}<p class="text-sm text-muted">Sin coincidencias.</p>
      {:else if mode === 'blocks'}<p class="text-sm text-muted">Los comandos aparecen aquí cuando el shell emite marcadores de integración.</p>{/if}
    {/if}
  </div>
</aside>
