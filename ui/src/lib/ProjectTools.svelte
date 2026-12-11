<script module lang="ts">
  export type FileDrafts = Record<string, { original: string; text: string }>
</script>

<script lang="ts">
  import { t } from './i18n.svelte'
  import { shortcutAction, shortcutKeyLabel, type Appearance } from './appearance'
  import { tick } from 'svelte'
  import { projectPanelWidth } from './layout'
import Choice from './Choice.svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { ArrowUp, ChevronRight, Copy, FileCode, FileText, Folder, FolderOpen, RefreshCw, X } from '@lucide/svelte'

  type Mode = 'files' | 'blocks' | 'search'
  type Root = { id: number; root: string }
  type Entry = { path: string; directory: boolean }
  type Listing = Root & { entries: Entry[]; limited: boolean }
  type Block = {
    id: number; pane: number; command: string; cwd: string; output: string
    exit_code: number | null; running: boolean; interrupted: boolean
  }

  let { mode, open, focused, cwd, roots, focusRequest, shortcuts, drafts = $bindable(), onClose, onPane, onMode }: {
    mode: Mode; open: boolean; focused: number; cwd: string | null; roots: number[]; focusRequest: number; shortcuts: Appearance['desktop']['shortcuts']; drafts: FileDrafts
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
  let file = $state<{ root: number; directory: string; path: string; contents: string | null } | null>(null)
  let error = $state('')
  let fileError = $state('')
  let pending = $state(false)
  let refresh = $state(0)
  let previewRequest = 0
  let lastCwd: string | null = null
  const showEditor = $derived(file !== null && mode !== 'blocks')
  let savingFile = $state(false)
  let saveError = $state('')
  let editorScroll = $state(0)
  let panel = $state<HTMLElement>()
  let panelWidth = $state(0)
  let preferredWidth = $state<number | null>(null)
  let resizing = $state<{ pointer: number; x: number; panelWidth: number; available: number } | null>(null)
  const panelPercent = $derived(panelWidth && panel?.parentElement
    ? Math.round(100 * panelWidth / Math.max(1, panel.parentElement.clientWidth - 6))
    : 0)

  function startResize(event: PointerEvent & { currentTarget: HTMLDivElement }) {
    if (event.button !== 0 || !event.isPrimary || !panel?.parentElement) return
    const available = panel.parentElement.clientWidth - event.currentTarget.offsetWidth
    if (available <= 0) return
    event.preventDefault()
    event.currentTarget.focus({ preventScroll: true })
    resizing = { pointer: event.pointerId, x: event.clientX, panelWidth, available }
    event.currentTarget.setPointerCapture(event.pointerId)
  }

  function resize(event: PointerEvent) {
    if (!resizing || resizing.pointer !== event.pointerId) return
    const width = resizing.panelWidth + resizing.x - event.clientX
    preferredWidth = projectPanelWidth(100 * width / resizing.available, showEditor)
  }

  function resizeWithKey(event: KeyboardEvent) {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
    event.preventDefault()
    preferredWidth = projectPanelWidth(panelPercent + (event.key === 'ArrowLeft' ? 5 : -5), showEditor)
  }

  const fileKey = $derived(file ? JSON.stringify([file.directory, file.path]) : '')
  const normalize = (text: string) => text.replaceAll('\r\n', '\n').replaceAll('\r', '\n')
  const editorText = $derived(drafts[fileKey]?.text ?? normalize(file?.contents ?? ''))
  const fileLines = $derived(editorText.split('\n'))
  const dirty = $derived(drafts[fileKey] !== undefined)
  const root = $derived(selectedRoot ?? directories[0]?.id)
  const scope = $derived(roots.join(','))
  const available = $derived(directories.find(item => item.id === root))
  const basename = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path

  $effect(() => {
    if (!open || focusRequest === lastFocusRequest) return
    lastFocusRequest = focusRequest
    if (mode !== 'files') void tick().then(() => { if (open) searchField?.focus() })
  })

  $effect(() => {
    if (!open) return
    const pane = focused
    const reportedCwd = cwd
    // The panel keeps its state while minimized; it only resets when the
    // reported directory actually changes.
    const reset = lastCwd !== reportedCwd
    lastCwd = reportedCwd
    if (reset) {
      selectedRoot = null
      directories = []
      directory = ''
      scrollPositions.files = 0
      if (!drafts[fileKey]) clearPreview()
    }
    const ids = [pane, ...scope.split(',').filter(Boolean).map(Number).filter(id => id !== pane)]
    let live = true
    invoke<Root[]>('project_roots', { ids, followCwd: true }).then(result => {
      if (!live) return
      directories = result
      if (!result.some(item => item.id === selectedRoot)) {
        selectedRoot = result[0]?.id ?? null
        directory = ''
        if (!drafts[fileKey]) clearPreview()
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
            invoke<Listing>('project_list', { id, path, followCwd: true, query: currentMode === 'search' ? search : '' })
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

  let afterConfirm = $state<(() => void) | null>(null)

  export function requestClose() {
    confirmFileChange(() => {
      clearPreview()
      onClose()
    })
  }

  function confirmFileChange(next: () => void) {
    if (savingFile || afterConfirm) return
    if (dirty) afterConfirm = next
    else next()
  }

  async function finishFileChange(save: boolean) {
    if (savingFile || !afterConfirm) return
    const next = afterConfirm
    if (save && !await saveFile()) return
    if (!save) delete drafts[fileKey]
    afterConfirm = null
    next()
  }

  function showConfirmation(dialog: HTMLDialogElement) {
    dialog.showModal()
  }

  function clearPreview() {
    previewRequest += 1
    file = null
    fileError = ''
    saveError = ''
    editorScroll = 0
  }

  function openEntry(listing: Listing, entry: Entry) {
    if (file?.directory === listing.root && file.path === entry.path) return
    confirmFileChange(() => selectEntry(listing, entry))
  }

  function selectEntry(listing: Listing, entry: Entry) {
    const id = listing.id
    if (entry.directory) {
      selectedRoot = id
      directory = entry.path
      clearPreview()
      scrollPositions.files = 0
      onMode('files')
      return
    }
    const request = ++previewRequest
    file = { root: id, directory: listing.root, path: entry.path, contents: null }
    fileError = ''
    saveError = ''
    editorScroll = 0
    void invoke<string>('project_preview', { id, path: entry.path, followCwd: true, expectedRoot: listing.root }).then(contents => {
      if (request === previewRequest && file) file = { ...file, contents }
    }).catch(reason => { if (request === previewRequest && file) fileError = String(reason) })
  }

  function editFile(text: string) {
    if (file?.contents == null || savingFile) return
    const original = drafts[fileKey]?.original ?? file.contents
    if (text === normalize(file.contents)) delete drafts[fileKey]
    else drafts[fileKey] = { original, text }
  }

  async function saveFile() {
    if (!file || !dirty || savingFile) return false
    const opened = file
    const key = fileKey
    const draft = drafts[key]
    const contents = draft.original.includes('\r\n') && !draft.original.replaceAll('\r\n', '').includes('\n')
      ? draft.text.replaceAll('\n', '\r\n') : draft.text
    savingFile = true
    saveError = ''
    try {
      await invoke('project_save', {
        id: opened.root, expectedRoot: opened.directory, path: opened.path, original: draft.original, contents,
      })
      delete drafts[key]
      if (file === opened) file = { ...opened, contents }
      return true
    } catch (reason) {
      if (file === opened) saveError = String(reason)
      return false
    } finally {
      savingFile = false
    }
  }

  async function copy(text: string) {
    try { await navigator.clipboard.writeText(text) }
    catch (reason) { error = String(reason) }
  }

  function status(block: Block) {
    if (block.running) return 'En ejecución'
    if (block.interrupted) return 'Interrumpido'
    if (block.exit_code === null) return 'Sin código de salida'
    return block.exit_code === 0 ? 'Correcto' : `${t('Salida')} ${block.exit_code}`
  }
</script>

{#if open}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (The ARIA window splitter is keyboard-operable.) -->
  <div role="separator" tabindex="0" aria-label={t("Ancho del panel derecho")} aria-controls="project-tools"
    aria-orientation="vertical" aria-valuemin={Math.min(panelPercent, showEditor ? 33 : 15)} aria-valuemax={80} aria-valuenow={panelPercent}
    class={['w-1.5 shrink-0 cursor-col-resize touch-none bg-content/10 hover:bg-accent/50 focus-visible:bg-accent', resizing && 'bg-accent/50']}
    onpointerdown={startResize} onpointermove={resize} onlostpointercapture={() => resizing = null} onkeydown={resizeWithKey}>
  </div>
{/if}
<aside id="project-tools" bind:this={panel} bind:clientWidth={panelWidth} hidden={!open}
  style:width={preferredWidth === null ? undefined : `calc((100% - 6px) * ${projectPanelWidth(preferredWidth, showEditor) / 100})`} data-wide={mode !== 'files'} data-editor={showEditor}
  aria-label={t(titles[mode])} class="project-tools min-h-0 shrink-0 border-l border-content/10 bg-panel">
  <div class="project-browser flex min-h-0 min-w-0 flex-1 flex-col">
    <header class="flex min-h-11 shrink-0 items-center justify-between gap-2 border-b border-content/10 px-3">
      <h2 class="font-medium">{t(titles[mode])}</h2>
      <div class="flex gap-1">
        <button class="weft-button weft-button--icon weft-button--compact" aria-label={t("Actualizar")} title={t("Actualizar")} onclick={() => refresh += 1}><RefreshCw size={15} aria-hidden="true" /></button>
        {#if !showEditor}<button class="weft-button weft-button--icon weft-button--compact" aria-label={t("Cerrar herramientas")} title={t("Cerrar herramientas")} onclick={requestClose}><X size={16} aria-hidden="true" /></button>{/if}
      </div>
    </header>
    <div class="mx-3 mt-3 flex gap-0.5 rounded-md bg-surface p-1" role="group" aria-label={t("Herramientas del panel derecho")}>
      {#each [{ key: 'files', label: t("Archivos") }, { key: 'blocks', label: t("Bloques") }, { key: 'search', label: t("Buscar") }] as const as tool}
        <button class="weft-button weft-button--quiet weft-button--compact min-w-0 flex-1 !px-0.5 !text-[11px]" aria-pressed={mode === tool.key} onclick={() => onMode(tool.key)}><span class="truncate">{tool.label}</span></button>
      {/each}
    </div>
    {#if mode === 'files'}
      <div class="grid gap-2 border-b border-content/10 p-3">
        {#if directories.length > 1}
          <div class="grid gap-1 text-xs">{t("Carpeta de proyecto")}
            <span class="min-w-0">
              <Choice label={t("Carpeta de proyecto")} value={String(selectedRoot ?? '')}
                options={directories.map(item => ({ value: String(item.id), label: item.root }))}
                onchange={next => { selectedRoot = Number(next); directory = ''; scrollPositions.files = 0; clearPreview() }} />
            </span>
          </div>
        {/if}
        <div class="flex min-w-0 items-center gap-2">
          <button class="weft-button weft-button--icon weft-button--compact" aria-label={t("Subir a la carpeta superior")} title={t("Subir a la carpeta superior")}
            disabled={!directory} onclick={() => confirmFileChange(() => { directory = directory.replace(/(^|[\\/])[^\\/]+$/, ''); scrollPositions.files = 0; clearPreview() })}><ArrowUp size={15} aria-hidden="true" /></button>
          <FolderOpen size={16} class="shrink-0 text-accent" aria-hidden="true" />
          <span class="min-w-0 truncate text-xs font-medium" title={directory ? `${available?.root}/${directory}` : available?.root}>{basename(directory || available?.root || '') || available?.root}</span>
        </div>
      </div>
    {:else}
      <div class="p-3">
        <input type="search" class="w-full rounded-lg border border-content/15 bg-surface px-3 py-2" maxlength="240"
          aria-label={mode === 'search' ? 'Buscar archivos y bloques' : 'Buscar bloques'}
          placeholder={mode === 'search' ? 'Nombres de archivos y bloques…' : 'Comando o salida…'} bind:this={searchField} value={query} oninput={event => queries[mode] = event.currentTarget.value}
          onkeydown={event => { if (event.key === 'Escape' && !event.isComposing) requestClose() }} />
      </div>
    {/if}
    <div bind:this={results} onscroll={event => { if (!pending && open) scrollPositions[mode] = event.currentTarget.scrollTop }} class="min-h-0 flex-1 overflow-auto px-3 py-2">
      {#if error}<p role="alert" class="text-sm break-words text-red-400">{t(error)}</p>{/if}
      {#if pending}<p role="status" class="text-sm text-muted">{t("Cargando…")}</p>{/if}
      {#if mode !== 'blocks'}
        {#each listings as listing (listing.id)}
          {#if mode === 'search' && listing.entries.length}
            <h3 class="truncate font-medium" title={listing.root}>{t("Archivos ·")} {listing.root}</h3>
          {/if}
          {#each listing.entries as entry (entry.path)}
            <button aria-current={file?.root === listing.id && file?.path === entry.path ? 'true' : undefined}
              class={['flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs hover:bg-content/5', entry.directory && 'font-semibold', file?.root === listing.id && file?.path === entry.path && 'bg-accent/15 text-accent']}
              title={entry.path} onclick={() => openEntry(listing, entry)}>
              {#if entry.directory}<Folder size={15} class="shrink-0 text-accent" aria-hidden="true" />
              {:else}<FileText size={15} class="shrink-0 text-muted" aria-hidden="true" />{/if}
              <span class="min-w-0 flex-1 truncate">{mode === 'files' ? basename(entry.path) : entry.path}</span>
              {#if entry.directory}<ChevronRight size={13} class="shrink-0 text-muted" aria-hidden="true" />{/if}
            </button>
          {/each}
          {#if listing.limited}<p class="text-xs text-muted">{t("Se alcanzó el límite de resultados de esta carpeta.")}</p>{/if}
        {/each}
      {/if}
      {#if mode === 'search' && blocks.length}<h3 class="font-medium">{t("Bloques")}</h3>{/if}
      {#each blocks as block (`${block.pane}:${block.id}`)}
        <details class="rounded-md border border-content/10 bg-surface">
          <summary class="cursor-pointer px-3 py-2 break-words">
            <span class="font-mono text-xs">{block.command || t("Comando sin nombre")}</span>
            <span class={['block text-xs', block.interrupted || block.exit_code ? 'text-red-400' : block.exit_code === 0 ? 'text-accent' : 'text-muted']}>{t(status(block))}</span>
          </summary>
          <div class="grid gap-2 border-t border-content/10 p-2">
            {#if block.cwd}<p class="font-mono text-xs break-words text-muted">{block.cwd}</p>{/if}
            {#if block.output}<pre class="max-h-60 overflow-auto font-mono text-xs whitespace-pre-wrap break-words">{block.output}</pre>{/if}
            <div class="flex flex-wrap gap-2 text-xs">
              {#if block.command}<button class="weft-button weft-button--compact" onclick={() => copy(block.command)}>{t("Copiar comando")}</button>{/if}
              {#if block.output}<button class="weft-button weft-button--compact" onclick={() => copy(block.output)}>{t("Copiar salida")}</button>{/if}
              <button class="weft-button weft-button--compact" onclick={() => onPane(block.pane)}>{t("Ir al panel")}</button>
            </div>
          </div>
        </details>
      {/each}
      {#if !pending && !error && !blocks.length && !listings.some(listing => listing.entries.length)}
        {#if mode === 'files'}<p class="text-sm text-muted">{t("Carpeta vacía.")}</p>
        {:else if query.trim()}<p class="text-sm text-muted">{t("Sin coincidencias.")}</p>
        {:else if mode === 'blocks'}<p class="text-sm text-muted">{t("Los comandos aparecen aquí cuando el shell emite marcadores de integración.")}</p>{/if}
      {/if}
    </div>
  </div>
  {#if showEditor && file}
    <section aria-label={t("Visor de archivos")} class="flex min-h-0 min-w-0 flex-col border-l border-content/10 bg-surface">
      <header class="flex min-h-11 shrink-0 items-stretch justify-between gap-1 border-b border-content/10 bg-panel pr-2">
        <div class="flex min-w-0 items-center gap-2 border-t-2 border-t-accent bg-surface px-3">
          <FileCode size={16} class="shrink-0 text-accent" aria-hidden="true" />
          <h3 class="min-w-0 truncate text-xs font-semibold" title={file.path}>{basename(file.path)}</h3>
          {#if dirty}<span class="shrink-0 text-accent" aria-label={t("Cambios sin guardar")}>●</span>{/if}
          <button class="weft-button weft-button--icon weft-button--compact" disabled={savingFile} aria-label={t("Cerrar archivo")} title={`${t("Cerrar archivo")} (Ctrl/Cmd + ${t(shortcutKeyLabel(shortcuts.close_file))})`}
            onclick={() => confirmFileChange(clearPreview)}><X size={14} aria-hidden="true" /></button>
        </div>
        <div class="flex shrink-0 items-center gap-1">
          <button class="weft-button weft-button--primary weft-button--compact" title={`${t("Guardar")} (Ctrl/Cmd + ${t(shortcutKeyLabel(shortcuts.save_file))})`} disabled={!dirty || savingFile} onclick={saveFile}>
            {t("Guardar")}
          </button>
          <button class="weft-button weft-button--icon weft-button--compact" aria-label={t("Copiar archivo")} title={t("Copiar archivo")}
            disabled={file.contents === null} onclick={() => { if (file?.contents != null) void copy(editorText) }}><Copy size={15} aria-hidden="true" /></button>
          <button class="weft-button weft-button--icon weft-button--compact" aria-label={t("Cerrar herramientas")} title={t("Cerrar herramientas")}
            onclick={requestClose}><X size={16} aria-hidden="true" /></button>
        </div>
      </header>
      {#if file.path !== basename(file.path)}
        <div class="truncate border-b border-content/10 px-4 py-2 text-xs text-muted" title={file.path}>{file.path.split(/[\\/]/).join(' / ')}</div>
      {/if}
      {#if fileError}<p role="alert" class="p-4 text-sm break-words text-red-400">{t(fileError)}</p>
      {:else if file.contents !== null}
        {#if saveError}<p role="alert" class="px-4 py-2 text-sm text-red-400">{t(saveError)}</p>{/if}
        {#key fileKey}
          <div class="flex min-h-0 flex-1 overflow-hidden font-mono text-[13px] leading-6">
            <div class="shrink-0 overflow-hidden border-r border-content/10 bg-panel" aria-hidden="true">
              <pre class="px-3 py-3 text-right text-muted select-none" style:transform={`translateY(-${editorScroll}px)`}>{fileLines.map((_, i) => i + 1).join('\n')}</pre>
            </div>
            <textarea aria-label={t("Contenido del archivo")} class="min-w-0 flex-1 resize-none overflow-auto bg-surface px-4 py-3 font-mono text-[13px] leading-6 outline-accent"
              wrap="off" spellcheck={false} autocapitalize="off" autocomplete="off" style:tab-size={4}
              value={editorText} readonly={savingFile}
              oninput={event => editFile(event.currentTarget.value)}
              onscroll={event => editorScroll = event.currentTarget.scrollTop}
              onkeydown={event => {
                const action = shortcutAction(event, shortcuts)
                if (action === 'save_file') {
                  event.preventDefault()
                  void saveFile()
                } else if (action === 'close_file') {
                  event.preventDefault()
                  confirmFileChange(clearPreview)
                }
              }}></textarea>
          </div>
        {/key}
        <footer class="flex shrink-0 items-center justify-between gap-2 border-t border-content/10 bg-panel px-3 py-1.5 text-xs text-muted">
          <span aria-live="polite">{savingFile ? t("Guardando…") : dirty ? t("Cambios sin guardar") : t("Guardado")}</span>
          {#if dirty}<button class="weft-button weft-button--quiet weft-button--compact ml-auto" disabled={savingFile} onclick={() => { delete drafts[fileKey]; saveError = '' }}>{t("Descartar cambios")}</button>{/if}
          <span class="tabular-nums">{fileLines.length} {fileLines.length === 1 ? t("línea") : t("líneas")}</span>
        </footer>
      {:else}<p role="status" class="p-4 text-sm text-muted">{t("Cargando archivo…")}</p>{/if}
    </section>
  {/if}
</aside>


{#if afterConfirm && file}
  <dialog use:showConfirmation oncancel={event => { event.preventDefault(); if (!savingFile) afterConfirm = null }}
    class="m-auto w-[min(28rem,92vw)] rounded-xl border border-content/15 bg-panel p-5 text-content backdrop:bg-black/50" aria-labelledby="file-confirm-title">
    <h2 id="file-confirm-title" class="text-lg font-semibold">{t("¿Guardar cambios?")}</h2>
    <p class="mt-2 break-all text-muted">{basename(file.path)}</p>
    {#if saveError}<p role="alert" class="mt-2 text-red-400">{t(saveError)}</p>{/if}
    <div class="mt-5 flex flex-wrap justify-end gap-2">
      <button class="weft-button" disabled={savingFile} onclick={() => afterConfirm = null}>{t("Cancelar")}</button>
      <button class="weft-button weft-button--quiet" disabled={savingFile} onclick={() => void finishFileChange(false)}>{t("No guardar")}</button>
      <button class="weft-button weft-button--primary" disabled={savingFile} onclick={() => void finishFileChange(true)}>{t("Guardar")}</button>
    </div>
  </dialog>
{/if}
