<script lang="ts">
  import { language, t } from './lib/i18n.svelte'
  import { onMount, tick } from 'svelte'
  import { invoke, isTauri } from '@tauri-apps/api/core'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import WindowControls, { type WindowControlLayout } from './lib/WindowControls.svelte'
  import Terminal from './lib/Terminal.svelte'
  import ShortcutHint from './lib/ShortcutHint.svelte'
  import FontPicker from './lib/FontPicker.svelte'
  import ProjectTools, { type FileDrafts } from './lib/ProjectTools.svelte'
  import Assistant from './lib/Assistant.svelte'
  import Usage from './lib/Usage.svelte'
  import ThemeEditor from './lib/ThemeEditor.svelte'
  import ProviderSettings from './lib/ProviderSettings.svelte'
  import { defaultAppearance, promptElements, promptSymbols, promptElementEnabled, setPromptElement, shellIntegrationChanged, shortcutAction, shortcutConflict, shortcutEntries, shortcutGroups, shortcutHint, shortcutKeyLabel, spacing, terminalFont, type Appearance, type PromptElement, type Shortcut } from './lib/appearance'
  import Switch from './lib/Switch.svelte'
  import Choice from './lib/Choice.svelte'
  import PaneTree from './lib/PaneTree.svelte'
  import { moveWithinGroup, panes, remapPane, sessionNumber, type Layout, type Orientation } from './lib/layout'
  import { customPreset, filterThemes, resolveTheme, themes, type CustomTheme } from './lib/themes'
  import { SquareTerminal, Plus, X, Pin, FolderOpen, Palette, RotateCcw, Save, Check, Search, Type, CircleCheck, CircleAlert, Columns2, Bot, ChartPie, SlidersHorizontal, KeyRound, Keyboard, PanelLeft, PanelLeftClose, Ellipsis, Droplet } from '@lucide/svelte'
  import { closeTerminal, createTerminal, createTerminalIn } from './lib/desktop'

  type PaneInfo = { title: string; exited: boolean; cwd: string | null }
  type Tool = 'files' | 'blocks' | 'search'
  type GitContext = { branch: string; dirty: boolean }
  type OpenedTab = { id: number; custom_title: string | null; pinned: boolean; layout: Layout; focused: number }
  type Tab = { id: number; title: string; customTitle: string | null; pinned: boolean; space: number; layout: Layout; focused: number }
  let tabs = $state<Tab[]>([])
  let active = $state<number | null>(null)
  let view = $state<'terminal' | 'appearance' | 'shortcuts' | 'providers' | 'assistant' | 'usage'>('terminal')
  let settingsSection = $state<'themes' | 'text' | 'terminal' | 'tabs' | 'window' | 'panels'>('themes')
  let appearance = $state<Appearance>(structuredClone(defaultAppearance))
  let savedAppearance = $state.raw(structuredClone(defaultAppearance))
  // Deep, key-order-insensitive comparison for the dirty flag that drives the
  // settings buttons: Cancel shows up and Save enables only with real edits.
  const stableJson = (value: unknown) => JSON.stringify(value, (_, item) => item instanceof Object && !Array.isArray(item) ? Object.fromEntries(Object.entries(item as Record<string, unknown>).sort()) : item)
  const appearanceDirty = $derived(stableJson($state.snapshot(appearance)) !== stableJson($state.snapshot(savedAppearance)))
  // Draft-driven so the opacity slider previews live across the whole app.
  const terminalOpacity = $derived(Math.min(100, Math.max(10, appearance.terminal.opacity)) / 100)
  // Live-preview controls (opacity, language) apply and persist on their own,
  // debounced, instead of waiting for Guardar cambios.
  let instantTimer: ReturnType<typeof setTimeout> | undefined
  function instantApply(patch: (next: Appearance) => void) {
    const next = structuredClone($state.snapshot(savedAppearance))
    patch(next)
    savedAppearance = next
    clearTimeout(instantTimer)
    instantTimer = setTimeout(() => {
      void invoke('settings_save', { appearance: $state.snapshot(savedAppearance) })
        .catch(reason => error = String(reason))
    }, 400)
  }
  const savedThemeLabel = $derived(savedAppearance.themes.find(item => item.name === savedAppearance.terminal.theme)?.name ?? themes.find(item => item.name === savedAppearance.terminal.theme)?.label ?? savedAppearance.terminal.theme)
  let transfer = $state<'import' | 'export' | null>(null)
  let transferText = $state('')
  let transferError = $state('')
  let savingAppearance = $state(false)
  let savingTheme = $state(false)
  let settingsReady = $state(false)
  let tools = $state<Tool | null>(null)
  let toolsFocus = $state(0)
  let lastTool = $state<Tool>('files')
  let toolTrigger: HTMLElement | undefined
  let sidebarExpanded = $state(false)
  let sidebarToggle = $state<HTMLButtonElement>()
  let spaceSequence = 0
  let spaceNames = $state<Partial<Record<number, string>>>({})
  let paneInfo = $state<Partial<Record<number, PaneInfo>>>({})
  const fontSize = $derived(appearance.terminal.font_size)
  const conflictingKeys = $derived(shortcutConflict(appearance.desktop.shortcuts))
  const inSettings = $derived(view === 'appearance' || view === 'shortcuts' || view === 'providers')
  $effect(() => { language.current = savedAppearance.desktop.language; document.documentElement.lang = language.current })
  let fileDrafts = $state<FileDrafts>({})
  let projectTools: ProjectTools | undefined = $state()

  let themeQuery = $state('')
  let themeKind = $state<'all' | 'dark' | 'light' | 'custom'>('all')
  let editingTheme = $state<{ original?: CustomTheme } | null>(null)
  const themeCatalog = $derived([
    ...themes.filter(preset => !appearance.themes.some(item => item.name === preset.name)),
    ...appearance.themes.map(customPreset),
  ])
  const visibleThemes = $derived(filterThemes(themeQuery, themeKind === 'custom' ? 'all' : themeKind, themeKind === 'custom' ? appearance.themes.map(customPreset) : themeCatalog))
  const selectedCustomTheme = $derived(appearance.themes.find(item => item.name === appearance.terminal.theme))

  async function saveTheme(name: string, edited?: CustomTheme) {
    if (!settingsReady || savingTheme || savingAppearance) return false
    const previous = appearance.terminal.theme
    const previousThemes = appearance.themes
    const original = edited ? editingTheme?.original?.name : undefined
    const custom = edited ?? appearance.themes.find(item => item.name === name)

    savingTheme = true
    error = ''
    if (edited) {
      appearance.themes = original
        ? appearance.themes.map(item => item.name === original ? edited : item)
        : [...appearance.themes, edited]
    }
    appearance.terminal.theme = name
    try {
      const persistedThemes = await invoke<CustomTheme[]>('settings_save_theme', {
        name, custom: custom ? $state.snapshot(custom) : null, original: original ?? null,
      })
      savedAppearance = {
        ...savedAppearance,
        terminal: { ...savedAppearance.terminal, theme: name },
        themes: persistedThemes,
      }
      return true
    } catch (reason) {
      appearance.terminal.theme = previous
      if (edited) appearance.themes = previousThemes
      error = String(reason)
      return false
    } finally {
      savingTheme = false
    }
  }

  async function applyTheme(custom: CustomTheme) {
    if (await saveTheme(custom.name, custom)) editingTheme = null
  }
  let error = $state('')
  let notice = $state('')
  let creating = $state(false)
  let paneBusy = $state(false)
  let draggedTab = $state<number | null>(null)
  let dropTab = $state<number | null>(null)
  let dragStart: { id: number; pointer: number; x: number; y: number } | null = null
  let suppressTabClick = false
  let renaming = $state<number | null>(null)
  let newName = $state('')
  let desktop = $state(false)
  let nativeWindowControls = $state<boolean | null>(null)
  let windowControlLayout = $state<WindowControlLayout>({ left: [], right: ['minimize', 'maximize', 'close'] })
  let workspaceNames = $state<string[]>([])
  let savingWorkspace = $state(false)
  let workspaceName = $state('')
  let closedTabs = $state<{ space: number; layout: unknown }[]>([])
  const theme = $derived(resolveTheme(appearance.terminal.theme, false, true, themeCatalog))
  const themeName = $derived(theme.name)
  const ordered = $derived([...tabs].sort((a, b) => Number(b.pinned) - Number(a.pinned)))
  const current = $derived(tabs.find(tab => tab.id === active))
  const workspace = $derived(ordered.filter(tab => tab.space === current?.space))
  const workspacePanes = $derived(workspace.flatMap(tab => panes(tab.layout)))
  const workspaceRoots = $derived(workspacePanes)
  function paneTitle(tab: Tab) {
    const info = paneInfo[tab.focused]
    const directory = info?.cwd?.split(/[\\/]/).filter(Boolean).at(-1)
    return directory ?? (info?.title || tab.title)
  }
  function sessionLabel(tab: Tab) {
    return tab.customTitle ?? spaceNames[tab.space] ?? paneTitle(tab)
  }

  function sessionDetail(tab: Tab) {
    return sessionNumber(ordered, tab, sessionLabel)
  }

  const currentDirectory = $derived(current ? paneInfo[current.focused]?.cwd : null)
  const shortDirectory = $derived(currentDirectory && currentDirectory.length > 46
    ? currentDirectory.replace(/^.+([\\/][^\\/]+[\\/][^\\/]+)$/, '…$1')
    : currentDirectory)
  let gitContext = $state<GitContext | null>(null)
  let refreshGitContext = () => {}

  $effect(() => {
    const id = current?.focused
    const directory = currentDirectory
    gitContext = null
    if (!desktop || view !== 'terminal' || id === undefined || !directory) return
    let live = true
    let request = 0
    let refresh: ReturnType<typeof setTimeout> | undefined
    async function readGitContext() {
      const currentRequest = ++request
      const result = await invoke<GitContext | null>('project_git_context', { id }).catch(() => null)
      if (!live || currentRequest !== request) return
      gitContext = result
      refresh = setTimeout(readGitContext, 2500)
    }
    refreshGitContext = () => {
      if (!live) return
      clearTimeout(refresh)
      void readGitContext()
    }
    void readGitContext()
    return () => { live = false; clearTimeout(refresh); refreshGitContext = () => {} }
  })


  onMount(() => {
    desktop = isTauri()
    if (!desktop) return
    let mounted = true
    let controlsTimer: ReturnType<typeof setTimeout> | undefined
    async function updateWindowControls(watching = false) {
      try {
        const preference = await invoke<{ layout: WindowControlLayout; watch: boolean }>('window_controls')
        if (!mounted) return
        const { layout, watch } = preference
        if (layout.left.join(',') !== windowControlLayout.left.join(',') ||
            layout.right.join(',') !== windowControlLayout.right.join(',')) {
          windowControlLayout = layout
        }
        watching = watch
      } catch (reason) {
        if (mounted && !watching) error = String(reason)
      }
      if (mounted && watching) controlsTimer = setTimeout(() => void updateWindowControls(true), 1200)
    }
    void getCurrentWindow().isDecorated().then(async decorated => {
      if (!mounted) return
      if (!decorated) await updateWindowControls()
      if (mounted) nativeWindowControls = decorated
    }).catch(reason => { if (mounted) error = String(reason) })
    void invoke<Appearance>('settings_load').then(config => {
      if (!mounted) return
      savedAppearance = structuredClone(config)
      appearance = config
      if (config.desktop.vertical_tabs) sidebarExpanded = true
      settingsReady = true
      if (config.desktop.show_explorer && !tools) tools = lastTool = 'files'
    }).catch(reason => { if (mounted) error = String(reason) })
    void addTab()
    void refreshWorkspaces()
    window.addEventListener('keydown', shortcuts, true)
    return () => {
      mounted = false
      clearTimeout(controlsTimer)
      window.removeEventListener('keydown', shortcuts, true)
    }
  })

  function openDialog(node: HTMLDialogElement) {
    node.showModal()
    node.querySelector('input')?.focus()
  }

  function shortcuts(event: KeyboardEvent) {
    if (!desktop || event.isComposing || event.getModifierState('AltGraph') ||
        renaming !== null || savingWorkspace || transfer || editingTheme) return
    const action = shortcutAction(event, savedAppearance.desktop.shortcuts)
    if (event.target instanceof HTMLElement && event.target.closest('dialog[open]')) return
    if (event.key === 'Escape' && event.target instanceof HTMLElement) {
      if (event.target.closest('[data-terminal-clipboard]')) return
      const menu = event.target.closest<HTMLDetailsElement>('.workbench-menu[open]')
      if (menu) {
        event.preventDefault()
        menu.open = false
        menu.querySelector('summary')?.focus()
        return
      }
    }
    if (!event.defaultPrevented && event.key === 'Escape' && view === 'terminal' && tools &&
        !(event.target instanceof HTMLTextAreaElement && event.target.dataset.terminalInput !== undefined)) {
      event.preventDefault()
      closeTools()
      return
    }
    if (!action || ['copy', 'paste', 'scroll_up', 'scroll_down', 'return_live', 'clear_selection', 'save_file', 'close_file'].includes(action)) return
    event.preventDefault()
    event.stopPropagation()
    if (event.repeat) return
    if (action === 'reopen_tab') withLeave(() => void reopenTab())
    else if (action === 'settings') view = 'appearance'
    else if (action === 'new_tab') withLeave(() => void addTab())
    else if (action === 'close_tab' && active !== null) void closeTab(active)
    else if (action === 'toggle_sessions') sidebarExpanded = !sidebarExpanded
    else if (current && view === 'terminal') {
      if (action === 'split_right' || action === 'split_down') {
        void changePane(action === 'split_right' ? 'SideBySide' : 'Stacked')
      } else if (action === 'close_pane' && 'Split' in current.layout) {
        void changePane()
      } else if (action === 'rename_tab') {
        rename(current)
      } else if (action === 'save_workspace') {
        workspaceName = spaceNames[current.space] ?? ''
        savingWorkspace = true
      } else if (action === 'next_pane') {
        const ids = panes(current.layout)
        focusPane(current.id, ids[(ids.indexOf(current.focused) + 1) % ids.length])
      } else if (action === 'search') {
        openTool('search')
      } else if (action === 'toggle_explorer' || action === 'toggle_blocks') {
        const mode = action === 'toggle_explorer' ? 'files' : 'blocks'
        if (tools === mode) closeTools()
        else openTool(mode)
      }
    }
  }

  async function addTab() {
    if (!desktop || creating) return
    creating = true
    error = ''
    try {
      const space = current?.space ?? ++spaceSequence
      const id = await createTerminal(100, 30, current?.focused)
      tabs = [...tabs, { id, title: 'Terminal', customTitle: null, pinned: false, space, layout: { Leaf: id }, focused: id }]
      active = id
      view = 'terminal'
    } catch (reason) { error = String(reason) }
    finally { creating = false }
  }

  const promptElementLabels: Record<PromptElement, string> = {
    user: 'Usuario', host: 'Equipo', directory: 'Carpeta', git: 'Rama Git', time: 'Hora local', node: 'Versión de Node',
  }

  async function closeTab(id: number) {
    const closing = tabs.find(tab => tab.id === id)
    if (!closing || paneBusy) return
    paneBusy = true
    try {
      const layout = await invoke<unknown>('tab_close', { tab: serializeTab(closing) })
      closedTabs = [...closedTabs.slice(-9), { space: closing.space, layout }]
      for (const pane of panes(closing.layout)) delete paneInfo[pane]
      const index = ordered.findIndex(tab => tab.id === id)
      const remaining = ordered.filter(tab => tab.id !== id)
      tabs = tabs.filter(tab => tab.id !== id)
      if (active === id) active = remaining[Math.min(index, remaining.length - 1)]?.id ?? null
    } catch (reason) { error = String(reason) }
    finally { paneBusy = false }
  }

  function focusPane(tabId: number, focused: number) {
    const tab = tabs.find(item => item.id === tabId)
    if (tab && tab.focused !== focused) {
      tab.focused = focused
    }
  }

  async function changePane(orientation?: Orientation, targetPane = current?.focused) {
    const tab = current
    if (!tab || targetPane === undefined || paneBusy) return
    closeWorkbenchMenus()
    paneBusy = true
    error = ''
    try {
      const closing = orientation ? null : targetPane
      const change = await invoke<{ layout: Layout; focused: number }>('pane_change', {
        layout: tab.layout,
        focused: targetPane,
        action: orientation ? { Split: orientation } : 'Close',
      })
      if (closing !== null) delete paneInfo[closing]
      // Preserve tab edits that occurred while the PTY was starting.
      const latest = tabs.find(item => item.id === tab.id)
      if (latest) {
        latest.layout = change.layout
        if (orientation || latest.focused === closing) focusPane(latest.id, change.focused)
        if (active === latest.id) terminalFocus += 1
      }
    } catch (reason) { error = String(reason) }
    finally { paneBusy = false }
  }

  async function reopenTab() {
    const previous = closedTabs.at(-1)
    if (!previous || creating || paneBusy) return
    creating = true
    try {
      const reopened = await invoke<OpenedTab>('tab_reopen', { tab: previous.layout })
      tabs = [...tabs, openedTab(reopened, previous.space)]
      closedTabs = closedTabs.filter(tab => tab !== previous)
      active = reopened.id
      view = 'terminal'
    } catch (reason) { error = String(reason) }
    finally { creating = false }
  }

  function moveTab(id: number, direction: number) {
    const index = ordered.findIndex(tab => tab.id === id)
    const target = ordered[index + direction]
    if (target) tabs = moveWithinGroup(ordered, id, target.id)
  }

  function collapseSidebar() {
    sidebarExpanded = false
    sidebarToggle?.focus()
  }

  function startTabDrag(event: PointerEvent & { currentTarget: HTMLButtonElement }, id: number) {
    if (event.button !== 0 || !event.isPrimary) return
    suppressTabClick = false
    dragStart = { id, pointer: event.pointerId, x: event.clientX, y: event.clientY }
  }

  function dragTab(event: PointerEvent & { currentTarget: HTMLButtonElement }) {
    if (dragStart?.pointer !== event.pointerId) return
    if (draggedTab === null && Math.hypot(event.clientX - dragStart.x, event.clientY - dragStart.y) < 6) return
    if (draggedTab === null) event.currentTarget.setPointerCapture(event.pointerId)
    draggedTab = dragStart.id
    const row = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>('[data-tab-id]')
    const target = tabs.find(tab => tab.id === Number(row?.dataset.tabId))
    const source = tabs.find(tab => tab.id === draggedTab)
    dropTab = source && target && source.id !== target.id && source.pinned === target.pinned ? target.id : null
  }

  function endTabDrag(event: PointerEvent) {
    if (dragStart?.pointer !== event.pointerId) return
    suppressTabClick = draggedTab !== null
    if (event.type === 'pointerup' && draggedTab !== null && dropTab !== null) {
      tabs = moveWithinGroup(ordered, draggedTab, dropTab)
    }
    dragStart = null
    draggedTab = dropTab = null
  }

  function selectTab(event: MouseEvent, id: number) {
    if (suppressTabClick && event.detail) {
      suppressTabClick = false
      return
    }
    withLeave(() => {
      active = id
      view = 'terminal'
    })
  }

  function rename(tab: Tab) {
    newName = sessionLabel(tab)
    renaming = tab.id
  }

  function saveName(event: SubmitEvent) {
    event.preventDefault()
    const title = [...newName].filter(ch => ch.charCodeAt(0) >= 32 && ch.charCodeAt(0) !== 127).slice(0, 64).join('').trim()
    const tab = tabs.find(item => item.id === renaming)
    if (tab) tab.customTitle = title || null
    renaming = null
  }

  function updatePane(id: number, details: Partial<PaneInfo>) {
    paneInfo[id] = { title: 'Terminal', exited: false, cwd: null, ...(paneInfo[id] ?? {}), ...details }
  }

  function showPane(id: number) {
    const tab = workspace.find(tab => panes(tab.layout).includes(id))
    if (tab) {
      active = tab.id
      focusPane(tab.id, id)
      tools = null
      view = 'terminal'
      terminalFocus += 1
    }
  }

  let terminalFocus = $state(0)
  let assistantSettings = $state(false)
  let assistantProject = $state<string | null>(null)
  let assistantTerminal = $state<number | null>(null)
  let assistantRecent = $state<string[]>([])

  function openAssistantSettings() {
    assistantSettings = true
    view = 'providers'
  }

  $effect(() => {
    if (view !== 'assistant' && view !== 'providers') assistantSettings = false
  })

  async function openAssistant() {
    if (view === 'assistant' || (assistantSettings && view === 'providers')) {
      view = 'assistant'
      return
    }
    view = 'assistant'
    notice = ''
    const tab = current
    if (!tab || !desktop) return
    assistantTerminal = tab.focused
    assistantRecent = []
    assistantProject = null
    try {
      const roots = await invoke<{ id: number; root: string }[]>('project_roots', { ids: workspacePanes })
      assistantProject = roots[0]?.root ?? null
      const blocks = await invoke<{ command: string }[]>('terminal_blocks', { ids: [tab.focused], query: '' })
      assistantRecent = blocks.map(block => block.command).filter(Boolean).slice(0, 100)
    } catch (reason) { error = String(reason) }
  }

  function openUsage() {
    view = 'usage'
    notice = ''
  }

  async function refreshWorkspaces() {
    try { workspaceNames = await invoke<string[]>('workspace_list') }
    catch (reason) { error = String(reason) }
  }

  const serializeTab = (tab: Tab) => ({
    id: tab.id, custom_title: tab.customTitle, pinned: tab.pinned, layout: tab.layout, focused: tab.focused,
  })

  const openedTab = (tab: OpenedTab, space: number): Tab => ({
    id: tab.id, title: 'Terminal', customTitle: tab.custom_title, pinned: tab.pinned,
    space, layout: tab.layout, focused: tab.focused,
  })

  async function saveWorkspace(event: SubmitEvent) {
    event.preventDefault()
    if (!current || paneBusy) return
    const space = current.space
    try {
      await invoke('workspace_save', {
        name: workspaceName,
        tabs: workspace.map(serializeTab),
        active,
      })
      savingWorkspace = false
      spaceNames[space] = workspaceName.trim()
      notice = `${t('Espacio guardado')}: ${workspaceName.trim()}`
      await refreshWorkspaces()
    } catch (reason) { error = String(reason) }
  }

  async function openWorkspace(name: string) {
    try {
      const opened = await invoke<{ tabs: OpenedTab[]; active: number }>('workspace_open', { name })
      const space = ++spaceSequence
      spaceNames[space] = name
      const added = opened.tabs.map(tab => openedTab(tab, space))
      tabs = [...tabs, ...added]
      active = added[opened.active]?.id ?? active
      view = 'terminal'
      notice = `${t('Espacio abierto')}: ${name}`
    } catch (reason) { error = String(reason) }
  }

  async function saveAppearance() {
    if (!settingsReady || savingAppearance || savingTheme || conflictingKeys) return
    savingAppearance = true
    error = ''
    const draft = $state.snapshot(appearance)
    try {
      await invoke('settings_save', { appearance: draft })
      // Prompt and listing settings only reach a shell through its startup
      // environment, so open panes restart themselves with the saved values.
      const restart = shellIntegrationChanged(savedAppearance.desktop, draft.desktop)
      if (draft.desktop.vertical_tabs && !savedAppearance.desktop.vertical_tabs) sidebarExpanded = true
      savedAppearance = draft
      if (restart) {
        await respawnPanes()
        notice = t("Terminales reiniciadas con la nueva configuración.")
      }
      // Stay on the settings page after saving; the changes already applied to
      // the workspace in the background.
    } catch (reason) { error = String(reason) }
    finally { savingAppearance = false }
  }

  /** Recreate every running pane in place: same directory, new shell startup. */
  async function respawnPanes() {
    const retired: number[] = []
    for (const tab of tabs) {
      let layout = tab.layout
      for (const pane of panes(tab.layout)) {
        if (paneInfo[pane]?.exited) continue
        const directory = paneInfo[pane]?.cwd ?? null
        let id: number
        try {
          id = await createTerminalIn(100, 30, directory)
        } catch {
          try { id = await createTerminalIn(100, 30, null) }
          catch { continue } // keep the old session rather than lose the pane
        }
        layout = remapPane(layout, pane, id)
        if (tab.focused === pane) tab.focused = id
        // `active` holds tab ids, not pane ids: remapping a pane never
        // changes which tab is selected.
        const info = paneInfo[pane]
        delete paneInfo[pane]
        if (info) paneInfo[id] = { ...info, exited: false }
        retired.push(pane)
      }
      tab.layout = layout
    }
    for (const id of retired) await closeTerminal(id).catch(() => {})
  }

  function cancelAppearance() {
    if (savingAppearance || savingTheme) return
    // Discard the draft but stay on the settings page; the Cancel button is
    // not an exit, clicking a session tab is.
    appearance = structuredClone(savedAppearance)
    notice = ''
  }

  // Leaving the settings page with draft edits asks first: save, discard, or
  // stay. Live-preview controls never trip this because they auto-apply.
  let pendingLeave: (() => void) | null = $state(null)
  function withLeave(action: () => void) {
    if (!inSettings || !appearanceDirty) { action(); return }
    pendingLeave = action
  }
  async function leaveSave() {
    await saveAppearance()
    const next = pendingLeave
    pendingLeave = null
    if (!appearanceDirty) next?.()
  }
  function leaveDiscard() {
    cancelAppearance()
    const next = pendingLeave
    pendingLeave = null
    next?.()
  }

  async function openTransfer(mode: 'import' | 'export') {
    transferError = ''
    transferText = ''
    transfer = mode
    if (mode === 'export') {
      try { transferText = await invoke<string>('settings_export', { appearance: $state.snapshot(appearance) }) }
      catch (reason) { transferError = String(reason) }
    }
  }

  async function importAppearance(event: SubmitEvent) {
    event.preventDefault()
    try {
      appearance = await invoke<Appearance>('settings_import', { text: transferText })
      transfer = null
      notice = 'Apariencia importada. Guarda los cambios para conservarla.'
    } catch (reason) { transferError = String(reason) }
  }

  function closeTools() {
    // Hiding the panel is a minimize: drafts and the open file survive in the
    // component, which only resets when the directory actually changes.
    hideTools()
  }

  function hideTools() {
    tools = null
    const trigger = toolTrigger
    toolTrigger = undefined
    if (trigger?.isConnected) void tick().then(() => trigger.focus())
    else terminalFocus += 1
  }

  function closeWorkbenchMenus(target?: EventTarget | null) {
    for (const menu of document.querySelectorAll<HTMLDetailsElement>('details.workbench-menu[open]')) {
      if (!(target instanceof Node && menu.contains(target))) menu.open = false
    }
  }

  function openTool(mode: Tool, trigger?: HTMLElement) {
    closeWorkbenchMenus()
    if (trigger) toolTrigger = trigger
    else if (!tools) toolTrigger = undefined
    tools = lastTool = mode
    toolsFocus += 1
  }

  function toggleTool(mode: Tool, trigger: HTMLElement) {
    closeWorkbenchMenus()
    if (tools === mode) closeTools()
    else openTool(mode, trigger)
  }
</script>

<svelte:window onpointerdown={event => closeWorkbenchMenus(event.target)}
  onkeydown={event => { if (event.key === 'Escape') closeWorkbenchMenus() }} />

{#snippet settingsActions()}
  <div class="flex gap-2">
    {#if appearanceDirty}<button class="weft-button" disabled={savingAppearance || savingTheme} onclick={cancelAppearance}>{t("Cancelar")}</button>{/if}
    <button class="weft-button weft-button--primary"
      disabled={!settingsReady || conflictingKeys || !appearanceDirty || savingAppearance || savingTheme} onclick={saveAppearance}>{t("Guardar cambios")}</button>
  </div>
{/snippet}

{#snippet closeSession(tab: Tab)}
  <button class="weft-button weft-button--icon weft-button--compact"
    aria-label={`${t("Cerrar terminal")} ${sessionLabel(tab)} ${sessionDetail(tab)}`.trim()} title={t("Cerrar terminal")}
    disabled={paneBusy} onclick={() => void closeTab(tab.id)}><X size={14} aria-hidden="true" /></button>
{/snippet}

<div
  class="workbench flex h-dvh min-h-80 flex-col overflow-hidden bg-surface font-sans text-sm text-content"
  style={`--weft-opacity:${terminalOpacity};--weft-surface-solid:${theme.surface};--weft-panel-solid:${theme.panel};--weft-text:${theme.text};--weft-muted:${theme.muted};--weft-accent:${theme.accent};--weft-surface:color-mix(in srgb,var(--weft-surface-solid) calc(var(--weft-opacity)*100%),transparent);--weft-panel:color-mix(in srgb,var(--weft-panel-solid) calc(var(--weft-opacity)*100%),transparent);color-scheme:${theme.kind}`}
>
  <header class="workbench-header flex min-h-12 shrink-0 items-center gap-2 border-b border-content/10 px-3 py-1.5"
    class:mac-titlebar={nativeWindowControls === true}>
    {#if nativeWindowControls === false && windowControlLayout.left.length}
      <WindowControls controls={windowControlLayout.left} side="left" onError={reason => error = reason} />
    {/if}
    <span class="flex shrink-0 items-center gap-2 font-semibold tracking-tight select-none" data-tauri-drag-region={desktop || undefined}><span class="weft-mark pointer-events-none"><SquareTerminal size={17} aria-hidden="true" /></span>Weft</span>
    {#if savedAppearance.desktop.vertical_tabs}
      <div class="min-w-6 flex-1 self-stretch" data-tauri-drag-region={desktop || undefined}></div>
    {:else}
    <nav class="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto p-1" aria-label={t("Pestañas abiertas")}>
      {#each ordered as tab (tab.id)}
        <div class={['session-tab flex shrink-0 items-center gap-1 rounded-md px-2', dropTab === tab.id && 'outline-1 outline-accent', active === tab.id && view === 'terminal' && 'session-tab-active']} data-tab-id={tab.id}>
          {#if savedAppearance.desktop.tab_close_left}{@render closeSession(tab)}{/if}
          {#if tab.pinned}<Pin size={12} aria-label={t("Fijada")} />{/if}
          <button class="max-w-36 cursor-grab truncate py-1.5 text-left font-semibold" aria-current={active === tab.id && view === 'terminal' ? 'page' : undefined}
            title={paneInfo[tab.focused]?.cwd ?? sessionLabel(tab)}
            onpointerdown={event => startTabDrag(event, tab.id)} onpointermove={dragTab}
            onpointerup={endTabDrag} onpointercancel={endTabDrag} onlostpointercapture={endTabDrag}
            onclick={event => selectTab(event, tab.id)} ondblclick={() => { if (!suppressTabClick) rename(tab) }}>
            {sessionLabel(tab)} {#if sessionDetail(tab)}<small class="text-muted">{sessionDetail(tab)}</small>{/if}
          </button>
          {#if !savedAppearance.desktop.tab_close_left}{@render closeSession(tab)}{/if}
        </div>
      {/each}
      {#if desktop}<div class="min-w-6 flex-1 self-stretch" data-tauri-drag-region></div>{/if}
    </nav>
    {/if}
    <button class="weft-button weft-button--icon" aria-label={t("Nueva pestaña")} title={`${t("Nueva pestaña")} · ${shortcutHint('new_tab', savedAppearance.desktop.shortcuts)}`} disabled={!desktop || creating} onclick={() => withLeave(() => void addTab())}><Plus size={17} aria-hidden="true" /></button>
    <button class="weft-button weft-button--icon" bind:this={sidebarToggle} aria-label={t("Sesiones y espacios guardados")} title={t("Sesiones y espacios guardados")} aria-expanded={sidebarExpanded} onclick={() => sidebarExpanded = !sidebarExpanded}><PanelLeft size={16} aria-hidden="true" /></button>
    {#if view === 'terminal' && current}
      {@const tab = current}
      <button class="weft-button weft-button--quiet" aria-label={t("Buscar en el espacio")} title={`${t("Buscar en el espacio")} · ${shortcutHint('search', savedAppearance.desktop.shortcuts)}`} aria-pressed={tools === 'search'} onclick={event => toggleTool('search', event.currentTarget)}><Search size={16} aria-hidden="true" /><span class="max-sm:sr-only">{t("Buscar")}</span></button>
      <details name="workbench-actions" class="workbench-menu">
        <summary class="weft-button weft-button--quiet"><Columns2 size={16} aria-hidden="true" /><span class="max-sm:sr-only">{t("Dividir")}</span></summary>
        <div class="workbench-menu-items" role="group" aria-label={t("Divisiones")}>
          <button class="weft-button weft-button--quiet w-full justify-start" disabled={paneBusy} onclick={event => { event.currentTarget.closest('details')?.removeAttribute('open'); void changePane('SideBySide') }}>{t("Dividir a la derecha")}<ShortcutHint action="split_right" bindings={savedAppearance.desktop.shortcuts} /></button>
          <button class="weft-button weft-button--quiet w-full justify-start" disabled={paneBusy} onclick={event => { event.currentTarget.closest('details')?.removeAttribute('open'); void changePane('Stacked') }}>{t("Dividir abajo")}<ShortcutHint action="split_down" bindings={savedAppearance.desktop.shortcuts} /></button>
          {#if 'Split' in tab.layout}<button class="weft-button weft-button--quiet w-full justify-start" disabled={paneBusy} onclick={event => { event.currentTarget.closest('details')?.removeAttribute('open'); void changePane() }}>{t("Cerrar panel")}<ShortcutHint action="close_pane" bindings={savedAppearance.desktop.shortcuts} /></button>{/if}
        </div>
      </details>
      <details name="workbench-actions" class="workbench-menu">
        <summary class="weft-button weft-button--icon" aria-label={t("Más acciones")} title={t("Más acciones")}><Ellipsis size={17} aria-hidden="true" /></summary>
        <div class="workbench-menu-items" role="group" aria-label={t("Acciones de sesión")}>
          <button class="weft-button weft-button--quiet w-full justify-start" onclick={event => { event.currentTarget.closest('details')?.removeAttribute('open'); workspaceName = spaceNames[tab.space] ?? ''; savingWorkspace = true }}>{t("Guardar espacio")}<ShortcutHint action="save_workspace" bindings={savedAppearance.desktop.shortcuts} /></button>
          <button class="weft-button weft-button--quiet w-full justify-start" onclick={event => { event.currentTarget.closest('details')?.removeAttribute('open'); rename(tab) }}>{t("Renombrar sesión")}<ShortcutHint action="rename_tab" bindings={savedAppearance.desktop.shortcuts} /></button>
          <button class="weft-button weft-button--quiet w-full justify-start" onclick={() => { closeWorkbenchMenus(); tab.pinned = !tab.pinned }}>{tab.pinned ? t("Desfijar sesión") : t("Fijar sesión")}</button>
          <button class="weft-button weft-button--quiet w-full justify-start" onclick={() => { closeWorkbenchMenus(); moveTab(tab.id, -1) }}>{t("Mover a la izquierda")}</button>
          <button class="weft-button weft-button--quiet w-full justify-start" onclick={() => { closeWorkbenchMenus(); moveTab(tab.id, 1) }}>{t("Mover a la derecha")}</button>
          <button class="weft-button weft-button--quiet w-full justify-start" onclick={event => { event.currentTarget.closest('details')?.removeAttribute('open'); void closeTab(tab.id) }}>{t("Cerrar sesión")}<ShortcutHint action="close_tab" bindings={savedAppearance.desktop.shortcuts} /></button>
        </div>
      </details>
    {/if}
    {#if nativeWindowControls === false && windowControlLayout.right.length}
      <WindowControls controls={windowControlLayout.right} side="right" onError={reason => error = reason} />
    {/if}
  </header>
  <div class="flex min-h-0 flex-1">
  <aside class="workbench-sidebar flex shrink-0 flex-col border-r border-content/10" class:sidebar-expanded={sidebarExpanded} class:w-12={!sidebarExpanded} aria-label={t("Navegación de Weft")}>
    {#if sidebarExpanded}
    <div class="flex items-center justify-between gap-2 px-4 pt-2">
      <h2 class="text-xs font-semibold text-muted">{t("Sesiones")}</h2>
      <div class="flex gap-1">
        <button class="weft-button weft-button--icon" aria-label={t("Nueva terminal")} title={t("Nueva terminal")}
          disabled={!desktop || creating} onclick={() => withLeave(() => void addTab())}><Plus size={16} aria-hidden="true" /></button>
        <button class="weft-button weft-button--icon" aria-label={t("Plegar sesiones")} title={t("Plegar sesiones")} onclick={collapseSidebar}>
          <PanelLeftClose size={16} aria-hidden="true" />
        </button>
      </div>
    </div>
    <div class="min-h-0 flex-1 overflow-auto px-2">
      {#each [true, false] as pinned}
        {#if ordered.some(tab => tab.pinned === pinned)}
          <h2 class="px-2 py-2 text-xs font-semibold text-muted">{pinned ? 'Fijadas' : t("Abiertas")}</h2>
          {#each ordered.filter(tab => tab.pinned === pinned) as tab (tab.id)}
            <div class={['flex items-center gap-1 rounded-md pr-1 hover:bg-content/5',
              active === tab.id && view === 'terminal' && 'session-tab-active',
              draggedTab === tab.id && 'cursor-grabbing opacity-60',
              dropTab === tab.id && 'outline-1 -outline-offset-1 outline-accent']}
              data-tab-id={tab.id}>
              {#if savedAppearance.desktop.tab_close_left}{@render closeSession(tab)}{/if}
              <button class="min-w-0 flex-1 touch-none cursor-grab truncate px-2 py-2 text-left select-none"
                aria-current={active === tab.id && view === 'terminal' ? 'page' : undefined}
                title={paneInfo[tab.focused]?.cwd ?? sessionLabel(tab)}
                onpointerdown={event => startTabDrag(event, tab.id)} onpointermove={dragTab}
                onpointerup={endTabDrag} onpointercancel={endTabDrag} onlostpointercapture={endTabDrag}
                onclick={event => selectTab(event, tab.id)}
                ondblclick={() => { if (!suppressTabClick) rename(tab) }}>
                {sessionLabel(tab)} <small class="text-muted">{sessionDetail(tab)}</small>
              </button>
              {#if !savedAppearance.desktop.tab_close_left}{@render closeSession(tab)}{/if}
            </div>
          {/each}
        {/if}
      {/each}
    </div>
    {#if workspaceNames.length > 0}
      <div class="max-h-48 overflow-auto border-t border-content/10 px-3 py-4">
        <h2 class="mb-2 px-2 text-[11px] font-medium uppercase tracking-widest text-muted">{t("Espacios guardados")}</h2>
        {#each workspaceNames as name}
          <button class="flex w-full items-center gap-2 truncate rounded-lg px-2 py-2 text-left text-muted hover:bg-content/5 hover:text-content" onclick={() => withLeave(() => void openWorkspace(name))}><FolderOpen size={16} class="shrink-0" aria-hidden="true" /><span class="truncate">{name}</span></button>
        {/each}
      </div>
    {/if}
    {:else}
      <button class="weft-button weft-button--icon mx-auto mt-2" aria-label={t("Espacios guardados")} title={t("Espacios guardados")} onclick={() => sidebarExpanded = true}><FolderOpen size={16} aria-hidden="true" /></button>
    {/if}
    <div class="mt-auto grid gap-1 border-t border-content/10 p-1">
      {#if closedTabs.length > 0}<button class="weft-button weft-button--quiet sidebar-action" aria-label={t("Reabrir última pestaña")} title={t("Reabrir última pestaña")} onclick={reopenTab}><RotateCcw size={16} aria-hidden="true" />{#if sidebarExpanded}{t("Reabrir pestaña")}{/if}</button>{/if}
      <button class="weft-button weft-button--quiet sidebar-action" aria-label={t("Asistente")} title={t("Asistente")} aria-current={view === 'assistant' ? 'page' : undefined} onclick={() => withLeave(() => void openAssistant())}><Bot size={17} aria-hidden="true" />{#if sidebarExpanded}{t("Asistente")}{/if}</button>
      <button class="weft-button weft-button--quiet sidebar-action" aria-label={t("Consumo de IA")} title={t("Consumo de IA")} onclick={() => withLeave(() => void openUsage())}><ChartPie size={17} aria-hidden="true" />{#if sidebarExpanded}{t("Consumo de IA")}{/if}</button>
      <button class="weft-button weft-button--quiet sidebar-action" aria-label={t("Ajustes")} title={t("Ajustes")} aria-current={inSettings ? 'page' : undefined} onclick={() => { view = 'appearance'; settingsSection = 'themes'; notice = '' }}><SlidersHorizontal size={17} aria-hidden="true" />{#if sidebarExpanded}{t("Ajustes")}{/if}</button>
    </div>
  </aside>
  <main class="flex min-w-0 flex-1 flex-col">
    {#if view === 'terminal' && current}
      <div class="workbench-context flex min-h-10 shrink-0 items-center gap-3 border-b border-content/10 px-3 py-1.5">
        <div class="min-w-0 flex-1 truncate font-mono text-xs text-muted" title={currentDirectory ?? undefined}>
          {shortDirectory ?? sessionLabel(current)}
        </div>
        {#if gitContext}<span class="max-w-40 truncate font-mono text-xs text-accent" title={gitContext.branch}>◇ {gitContext.branch}</span><span class="hidden whitespace-nowrap text-xs text-muted sm:inline">{gitContext.dirty ? t("Cambios locales") : t("Árbol limpio")}</span>{/if}
        <button class="weft-button weft-button--quiet" aria-label={t("Panel derecho")} aria-expanded={!!tools} aria-controls="project-tools" aria-pressed={!!tools} onclick={event => tools ? closeTools() : openTool(lastTool, event.currentTarget)}>{t("Panel derecho")}</button>
      </div>
    {/if}
    {#if error}<div role="alert" class="flex items-start gap-2 border-b border-red-400/20 bg-red-400/10 px-6 py-3 text-red-400"><CircleAlert size={16} class="mt-0.5 shrink-0" aria-hidden="true" />{t(error)}</div>{/if}
    {#if notice}<div role="status" class="flex items-center gap-2 px-6 py-2 text-xs text-accent"><CircleCheck size={15} aria-hidden="true" />{t(notice)}</div>{/if}
    {#if view === 'appearance'}
      <section class="mx-auto min-h-0 w-full max-w-5xl flex-1 overflow-auto px-6 py-6 lg:px-10">
        <div class="flex flex-wrap items-center justify-between gap-3">
          <h1 class="text-2xl font-semibold tracking-tight">{t("Apariencia")}</h1>
          {@render settingsActions()}
        </div>
        <label class="my-4 flex items-center justify-between gap-4 rounded-xl border border-content/10 bg-panel px-4 py-3">
          {t("Idioma")}
          <div class="w-40"><Choice label={t("Idioma")} value={appearance.desktop.language} options={[{ value: 'es', label: 'Español' }, { value: 'en', label: 'English' }]} onchange={value => { appearance.desktop.language = value as 'es' | 'en'; instantApply(next => next.desktop.language = value as 'es' | 'en') }} /></div>
        </label>
        {#if settingsSection === 'themes'}
        <fieldset id="appearance-themes" class="settings-card">
          <legend class="font-semibold">{t("Temas")}</legend>
          <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
            <span class="text-sm font-medium" aria-live="polite">{savingTheme ? t("Guardando tema…") : `${t("Tema activo")}: ${savedThemeLabel}`}</span>
            <div class="flex gap-2">
              <button class="weft-button" disabled={!settingsReady || savingTheme || savingAppearance} onclick={() => editingTheme = {}}>{t("Crear tema")}</button>
              {#if selectedCustomTheme}<button class="weft-button" disabled={!settingsReady || savingTheme || savingAppearance} onclick={() => editingTheme = { original: selectedCustomTheme }}>{t("Editar tema")}</button>{/if}
            </div>
          </div>
          <div class="mb-5 flex flex-wrap items-center justify-between gap-3">
            <div class="relative min-w-40 flex-1">
              <Search size={16} class="pointer-events-none absolute top-3 left-3 text-muted" aria-hidden="true" />
              <input aria-label={t("Buscar temas")} type="search" bind:value={themeQuery} placeholder={t("Buscar un tema…")} class="w-full rounded-lg border border-content/15 bg-panel py-2.5 pr-3 pl-9 text-sm outline-accent placeholder:text-muted" />
            </div>
            <div role="group" aria-label={t("Filtrar temas")} class="flex rounded-lg border border-content/10 p-1">
              {#each [{ value: 'all', label: t("Todos") }, { value: 'dark', label: t("Oscuros") }, { value: 'light', label: t("Claros") }, { value: 'custom', label: t("Personalizados") }] as filter}
                <button aria-pressed={themeKind === filter.value} class="weft-button weft-button--quiet weft-button--compact" onclick={() => themeKind = filter.value as typeof themeKind}>{filter.label}</button>
              {/each}
            </div>
          </div>
          <div role="region" aria-label={t("Catálogo de temas")} class="grid h-[clamp(13rem,42dvh,25rem)] grid-cols-2 content-start gap-3 overflow-y-auto overscroll-contain p-1 lg:grid-cols-3">
            {#each visibleThemes as option (option.name)}
              <button aria-label={option.label} aria-pressed={themeName === option.name} class={['theme-tile rounded-xl border p-3 text-left transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent', themeName === option.name ? 'border-accent bg-accent/5' : 'border-content/10 hover:border-content/30']} aria-disabled={!settingsReady || savingTheme || savingAppearance} onclick={() => void saveTheme(option.name)}>
                <span class="mb-3 block rounded-md p-3 font-mono text-[11px] leading-relaxed" style={`background:${option.surface};color:${option.text}`}>
                  <span style={`color:${option.accent}`}>~/weft</span><span style={`color:${option.muted}`}>{' $ '}</span>git status<br />
                  <span style={`color:${option.ansi[2]}`}>working tree clean</span>
                  <span class="mt-3 flex gap-1" aria-hidden="true">{#each option.ansi.slice(1, 7) as color}<span class="h-1.5 flex-1 rounded-sm" style:background={color}></span>{/each}</span>
                </span>
                <span class="flex items-center justify-between gap-2"><span class="text-xs font-medium">{option.label}</span>{#if themeName === option.name}<Check size={15} class="text-accent" aria-hidden="true" />{/if}</span>
              </button>
            {/each}
            {#if visibleThemes.length === 0}<p role="status" class="col-span-full py-6 text-sm text-muted">{t("Ningún tema coincide con la búsqueda.")}</p>{/if}
          </div>
        </fieldset>
        {/if}
        {#if settingsSection === 'text'}
        <fieldset id="appearance-text" class="settings-card">
          <legend class="font-semibold">{t("Texto y cursor")}</legend>
          <div class="flex items-center justify-between gap-6">
            <label for="font" class="flex items-center gap-2 font-medium"><Type size={17} aria-hidden="true" />{t("Tamaño de letra")}</label>
            <div class="flex items-center gap-4"><input id="font" type="range" min="8" max="48" bind:value={appearance.terminal.font_size} class="w-32 accent-accent" /><output for="font" class="w-12 text-right text-muted tabular-nums">{fontSize} px</output></div>
          </div>
          <div class="mt-4 flex items-center justify-between gap-6">
            <label for="opacity" class="flex items-center gap-2 font-medium"><Droplet size={17} aria-hidden="true" />{t("Opacidad")}</label>
            <div class="flex items-center gap-4"><input id="opacity" type="range" min="10" max="100" step="5" bind:value={appearance.terminal.opacity} oninput={event => { const value = Number((event.currentTarget as HTMLInputElement).value); appearance.terminal.opacity = value; instantApply(next => next.terminal.opacity = value) }} class="w-32 accent-accent" /><output for="opacity" class="w-12 text-right text-muted tabular-nums">{appearance.terminal.opacity} %</output></div>
          </div>
          <div class="mt-4 grid gap-4 sm:grid-cols-2">
            <label class="grid gap-2">{t("Familia monoespaciada")}
              <FontPicker value={appearance.desktop.font_family} onchange={family => appearance.desktop.font_family = family} />
            </label>
            <label class="grid gap-2">Cursor
              <div><Choice label={t("Cursor")} value={appearance.desktop.cursor} options={[{ value: 'underline', label: t("Subrayado") }, { value: 'bar', label: t("Barra") }, { value: 'block', label: t("Bloque") }]} onchange={value => appearance.desktop.cursor = value as Appearance['desktop']['cursor']} /></div>
            </label>
          </div>
          <div class="mt-4 overflow-auto rounded-lg border border-content/10 bg-surface" aria-label={t("Vista previa del terminal")}
            style:background={theme.surface} style:color={theme.text}
            style:font-size={`${fontSize}px`} style:font-family={terminalFont(appearance.desktop.font_family)}
            style:line-height={spacing[appearance.desktop.density].height} style:padding={`${spacing[appearance.desktop.density].padding}px`}>
            <span style:color={theme.accent}>~/projects</span><span style:color={theme.muted}>{' $ '}</span>cargo test<br />
            <span style:color={`${theme.ansi[2]}`}>ok</span><br />
            <span style:color={theme.muted}>{'$ '}</span><span aria-hidden="true" class={['weft-caret inline-block w-[1ch] border-accent align-middle',
              appearance.desktop.cursor === 'block' ? 'h-[1em] bg-accent/60' : appearance.desktop.cursor === 'bar' ? 'h-[1em] border-l-2' : 'h-[1em] border-b-2']}></span>
          </div>
        </fieldset>
        {/if}
        {#if settingsSection === 'terminal'}
        <fieldset id="appearance-terminal" class="settings-card">
          <legend>{t("Personalizar terminal")}</legend>
          <div class="flex flex-wrap items-center justify-between gap-4">
            <span class="font-medium">{t("Origen del prompt")}</span>
            <div role="group" aria-label={t("Origen del prompt")} class="flex rounded-lg border border-content/10 p-1">
              <button aria-pressed={!appearance.desktop.terminal_context} class="weft-button weft-button--quiet weft-button--compact" onclick={() => appearance.desktop.terminal_context = false}>{t("Shell del sistema")}</button>
              <button aria-pressed={appearance.desktop.terminal_context} class="weft-button weft-button--quiet weft-button--compact" onclick={() => appearance.desktop.terminal_context = true}>Weft</button>
            </div>
          </div>
          {#if appearance.desktop.terminal_context}
            <div class="mt-4 grid gap-4 rounded-xl border border-content/15 bg-surface/40 p-4">
              <div class="flex items-center justify-between gap-4">
                <span class="font-semibold">{t("Elementos del prompt")}</span>
                <button class="weft-button weft-button--quiet" onclick={() => {
                  appearance.desktop.prompt_user = false
                  appearance.desktop.prompt_host = false
                  appearance.desktop.prompt_hide_directory = false
                  appearance.desktop.prompt_hide_git = false
                  appearance.desktop.prompt_time = false
                  appearance.desktop.prompt_node = false
                  appearance.desktop.prompt_symbol = 'chevron'
                }}>{t("Restablecer prompt")}</button>
              </div>
              <div role="group" aria-label={t("Elementos del prompt")} class="flex flex-wrap gap-2">
                {#each promptElements as element (element)}
                  {@const enabled = promptElementEnabled(appearance.desktop, element)}
                  <button
                    aria-pressed={enabled}
                    class={['flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs font-medium transition-colors',
                      enabled ? 'border-accent bg-accent/15 text-content' : 'border-content/20 text-muted hover:border-content/40']}
                    onclick={() => setPromptElement(appearance.desktop, element, !enabled)}
                  >
                    {#if enabled}<Check size={12} class="text-accent" aria-hidden="true" />{/if}
                    {t(promptElementLabels[element])}
                  </button>
                {/each}
              </div>
              <div class="flex items-center justify-between gap-4">
                <span class="font-medium">{t("Símbolo de entrada")}</span>
                <div class="w-24"><Choice mono label={t("Símbolo de entrada")} value={appearance.desktop.prompt_symbol} options={Object.entries(promptSymbols).map(([value, symbol]) => ({ value, label: symbol }))} onchange={value => appearance.desktop.prompt_symbol = value as keyof typeof promptSymbols} /></div>
              </div>
              <div class="rounded-lg p-3 font-mono" style:background={theme.surface} style:color={theme.text} aria-label={t("Vista previa del prompt")}>
                {#if promptElements.some(element => promptElementEnabled(appearance.desktop, element))}
                  <div class="mb-1 flex flex-wrap gap-x-3">
                    {#if promptElementEnabled(appearance.desktop, 'user')}<span style:color={theme.ansi[6]}>{t("usuario")}</span>{/if}
                    {#if promptElementEnabled(appearance.desktop, 'host')}<span style:color={theme.ansi[6]}>{t("equipo")}</span>{/if}
                    {#if promptElementEnabled(appearance.desktop, 'directory')}<span style:color={theme.ansi[6]}>▸ ~/projects</span>{/if}
                    {#if promptElementEnabled(appearance.desktop, 'git')}<span style:color={theme.ansi[2]}>⑂ main</span>{/if}
                    {#if promptElementEnabled(appearance.desktop, 'time')}<span>15:48</span>{/if}
                    {#if promptElementEnabled(appearance.desktop, 'node')}<span>Node v22.0.0</span>{/if}
                  </div>
                {/if}
                <span>{promptSymbols[appearance.desktop.prompt_symbol]}</span>
              </div>
            </div>
          {/if}
          <div class="mt-4 flex items-center justify-between gap-4">
            <label for="listing-icons">{t("Iconos en ls y ll")}</label>
            <Switch id="listing-icons" label={t("Iconos en ls y ll")} checked={appearance.desktop.listing_icons} onchange={value => appearance.desktop.listing_icons = value} />
          </div>
          <p class="mt-2 text-sm text-muted">{t("Al guardar, las terminales abiertas se reinician y aplican la nueva configuración del prompt o de los listados.")}</p>
        </fieldset>
        {/if}
        {#if settingsSection === 'tabs'}
        <fieldset id="appearance-tabs" class="settings-card">
          <legend>{t("Pestañas")}</legend>
          <div class="flex items-center justify-between gap-4">
            <label for="vertical-tabs">{t("Pestañas verticales en la barra lateral")}</label>
            <Switch id="vertical-tabs" label={t("Pestañas verticales en la barra lateral")} checked={appearance.desktop.vertical_tabs} onchange={value => appearance.desktop.vertical_tabs = value} />
          </div>
          <div class="mt-3 flex items-center justify-between gap-4">
            <label for="tab-close-left">{t("Botón de cierre a la izquierda")}</label>
            <Switch id="tab-close-left" label={t("Botón de cierre a la izquierda")} checked={appearance.desktop.tab_close_left} onchange={value => appearance.desktop.tab_close_left = value} />
          </div>
        </fieldset>
        {/if}
        {#if settingsSection === 'window'}
        <fieldset id="appearance-window" class="settings-card">
          <legend class="font-semibold">{t("Ventana")}</legend>
          <label class="grid gap-2">{t("Densidad")}
            <div class="w-48"><Choice label={t("Densidad")} value={appearance.desktop.density} options={[{ value: 'compact', label: t("Compacta") }, { value: 'normal', label: 'Normal' }, { value: 'comfortable', label: t("Amplia") }]} onchange={value => appearance.desktop.density = value as Appearance['desktop']['density']} /></div>
          </label>
        </fieldset>
        {/if}
        {#if settingsSection === 'panels'}
        <fieldset id="appearance-panels" class="settings-card">
          <legend class="font-semibold">{t("Paneles")}</legend>
          <div class="flex items-center justify-between gap-4">
            <label for="show-explorer">{t("Mostrar el explorador al abrir Weft")}</label>
            <Switch id="show-explorer" label={t("Mostrar el explorador al abrir Weft")} checked={appearance.desktop.show_explorer} onchange={value => appearance.desktop.show_explorer = value} />
          </div>
        </fieldset>
        {/if}
        <div class="mt-8 flex flex-wrap justify-between gap-3">
          <div class="flex flex-wrap gap-3">
            <button class="weft-button weft-button--quiet" disabled={!settingsReady || savingTheme || savingAppearance} onclick={() => openTransfer('import')}>{t("Importar TOML")}</button>
            <button class="weft-button weft-button--quiet" disabled={!settingsReady || conflictingKeys || savingTheme || savingAppearance} onclick={() => openTransfer('export')}>{t("Exportar TOML")}</button>
          </div>
        </div>
      </section>
    {:else if view === 'shortcuts'}
      <section class="mx-auto min-h-0 w-full max-w-5xl flex-1 overflow-auto px-5 py-6 lg:px-10">
        <div class="mb-5 flex flex-wrap items-center justify-between gap-3">
          <h1 class="text-2xl font-semibold tracking-tight">{t("Atajos de teclado")}</h1>
          {@render settingsActions()}
        </div>
        {#if conflictingKeys}<p role="alert" class="mb-3 text-sm text-red-400">{t("Hay combinaciones repetidas. Elige una distinta para cada acción.")}</p>{/if}
        <div class="divide-y divide-content/10 overflow-hidden rounded-xl border border-content/10 bg-panel">
          {#each shortcutEntries as [action, item] (action)}
            <div class="flex flex-wrap items-center justify-between gap-3 px-4 py-3">{t(item.label)}
              <span class="flex items-center gap-2 text-xs text-muted">
                <kbd class="rounded border border-content/15 bg-surface px-2 py-1">{t(shortcutGroups[item.group].label)}</kbd>
                <span class="w-24">
                  <Choice label={t(item.label)} mono value={appearance.desktop.shortcuts[action]}
                    options={shortcutGroups[item.group].keys.map(code => ({ value: code, label: t(shortcutKeyLabel(code)) }))}
                    onchange={next => appearance.desktop.shortcuts[action] = next} />
                </span>
              </span>
            </div>
          {/each}
        </div>
        <button class="weft-button mt-4" onclick={() => appearance.desktop.shortcuts = { ...defaultAppearance.desktop.shortcuts }}>{t("Restablecer atajos")}</button>
      </section>
    {:else if view === 'assistant' || view === 'providers'}
      {#if view === 'providers'}
        {#if assistantSettings}<button class="weft-button mx-5 mt-3 w-fit" onclick={() => view = 'assistant'}>{t("Volver al asistente")}</button>{/if}
        <ProviderSettings {desktop} />
      {/if}
      {#if view === 'assistant' || assistantSettings}
        <div class={['min-h-0 flex-1 overflow-hidden', view !== 'assistant' && 'hidden']}>
          <Assistant project={assistantProject} terminal={assistantTerminal} recent={assistantRecent}
            visible={view === 'assistant'} onSettings={openAssistantSettings} />
        </div>
      {/if}
    {:else if view === 'usage'}
      <Usage />
    {/if}
    <!-- Keep the workspace mounted so switching views preserves editor and PTY state. -->
    {#if current}
      <section aria-label={t("Espacio de terminal")} class={['min-h-0 flex-1 flex-col', view === 'terminal' ? 'flex' : 'hidden']}>
        <div class="relative flex min-h-0 flex-1 overflow-hidden">
          <div class="min-h-0 min-w-0 flex-1 overflow-hidden">
            {#key current.id}
              {@const tab = current}
              {#snippet pane(id: number)}
                <div class={['terminal-frame flex h-full min-h-0 min-w-0 flex-col overflow-hidden', tab.focused === id && 'terminal-frame-focused']}>
                  <div class={['flex shrink-0 items-center gap-2 border-b px-2 py-1 text-xs', 'border-content/10 bg-surface']}>
                    <span class="min-w-0 flex-1 truncate font-mono text-muted" title={paneInfo[id]?.cwd}>{id === panes(tab.layout)[0] ? 'Terminal' : t("Terminal dividida")}</span>
                    {#if paneInfo[id]?.exited}<span class="shrink-0 text-muted">{t("Terminado")}</span>{/if}
                    {#if tab.focused === id}<span class="shrink-0 font-medium text-accent">{t("● En foco")}</span>{/if}
                    {#if 'Split' in tab.layout}
                      <button class="weft-button weft-button--icon weft-button--compact"
                        aria-label={`${t("Cerrar panel")} ${panes(tab.layout).indexOf(id) + 1}`} title={t("Cerrar panel")}
                        disabled={paneBusy} onclick={() => void changePane(undefined, id)}><X size={14} aria-hidden="true" /></button>
                    {/if}
                  </div>
                  <div class="min-h-0 flex-1">
                    <Terminal {id} prompt={savedAppearance.desktop} branch={tab.focused === id ? gitContext?.branch : undefined} shortcuts={savedAppearance.desktop.shortcuts} fontSize={savedAppearance.terminal.font_size} opacity={terminalOpacity} {themeName} customTheme={themeName === selectedCustomTheme?.name ? theme : undefined} background={theme.surface} foreground={theme.text} cursorColor={theme.accent}
                      fontFamily={savedAppearance.desktop.font_family} cursor={savedAppearance.desktop.cursor} density={savedAppearance.desktop.density}
                      focused={view === 'terminal' && tab.focused === id} focusRequest={terminalFocus} onFocus={() => focusPane(tab.id, id)}
                      onRan={() => refreshGitContext()}
                      onTitle={title => updatePane(id, { title: title || 'Terminal' })}
                      onDirectory={cwd => updatePane(id, { cwd })}
                      onExit={() => updatePane(id, { exited: true })} />
                  </div>
                </div>
              {/snippet}
              <PaneTree layout={tab.layout} {pane} update={layout => { if (!paneBusy) tab.layout = layout }} />
            {/key}
          </div>
          {#if desktop}
            {#key current.space}
              <ProjectTools bind:this={projectTools} mode={tools ?? lastTool} open={tools !== null} focused={current.focused} cwd={currentDirectory ?? null} roots={workspaceRoots} focusRequest={toolsFocus} shortcuts={savedAppearance.desktop.shortcuts} bind:drafts={fileDrafts} onClose={hideTools} onPane={showPane} onMode={mode => openTool(mode)} />
            {/key}
          {/if}
        </div>
        <footer class="flex min-h-7 shrink-0 items-center justify-between gap-4 border-t border-content/10 px-3 text-xs text-muted">
          <span class="min-w-0 truncate font-mono" >Terminal · {theme.label}</span>
          <span class="shrink-0">{panes(current.layout).length} {panes(current.layout).length === 1 ? t("panel") : t("paneles")}</span>
        </footer>
      </section>
    {:else if view === 'terminal'}
      <section class="flex flex-1 items-center justify-center p-8"><div class="max-w-sm">
        <h1 class="text-2xl font-semibold">{t("Tu espacio, listo para trabajar")}</h1>
        <p class="mt-3 leading-relaxed text-muted">{desktop ? t("Abre una terminal para empezar una sesión con tu shell.") : t("Abre Weft mediante Tauri para conectar esta interfaz con el motor Rust.")}</p>
        <button disabled={!desktop || creating} class="weft-button weft-button--primary mt-6" onclick={addTab}>{creating ? t("Abriendo…") : t("Nueva terminal")}</button>
      </div></section>
    {/if}
  </main>
  {#if inSettings}
    <nav aria-label={t("Ajustes")} class="settings-nav">
      <h2 class="px-2 pb-2 text-xs font-semibold text-muted">{t("Ajustes")}</h2>
      <button class="weft-button weft-button--quiet" aria-current={view === 'appearance' ? 'page' : undefined} onclick={() => view = 'appearance'}><Palette size={16} aria-hidden="true" /> {t("Apariencia")}</button>
      {#if view === 'appearance'}
        <div class="settings-links">
          {#each [{ id: 'themes', label: t("Temas") }, { id: 'text', label: t("Texto y cursor") }, { id: 'terminal', label: t("Personalizar terminal") }, { id: 'tabs', label: t("Pestañas") }, { id: 'window', label: t("Ventana") }, { id: 'panels', label: t("Paneles") }] as section}
            <button aria-current={settingsSection === section.id ? 'page' : undefined} onclick={() => settingsSection = section.id as typeof settingsSection}>{section.label}</button>
          {/each}
        </div>
      {/if}
      <button class="weft-button weft-button--quiet" aria-current={view === 'shortcuts' ? 'page' : undefined} onclick={() => view = 'shortcuts'}><Keyboard size={16} aria-hidden="true" /> {t("Atajos de teclado")}</button>
      <button class="weft-button weft-button--quiet" aria-current={view === 'providers' ? 'page' : undefined} onclick={() => view = 'providers'}><KeyRound size={16} aria-hidden="true" /> {t("Proveedor de IA")}</button>
    </nav>
  {/if}
  </div>
  {#if editingTheme}
    <ThemeEditor initial={editingTheme.original} base={selectedCustomTheme ? resolveTheme(theme.kind === 'light' ? 'weft-light' : 'weft-dark', false, true) : theme}
      reserved={[...themeCatalog.map(item => item.name), 'dark', 'light']} onApply={applyTheme} onCancel={() => editingTheme = null} />
  {/if}
  {#if pendingLeave}
    <dialog use:openDialog class="m-auto w-full max-w-md rounded-2xl bg-panel p-0 text-content backdrop:bg-black/50" oncancel={() => { pendingLeave = null }}>
      <form class="w-full max-w-md rounded-2xl border border-content/15 bg-panel p-6" onsubmit={event => { event.preventDefault(); void leaveSave() }}>
        <h2 class="text-lg font-semibold">{t("¿Desea guardar los cambios?")}</h2>
        <p class="mt-2 text-sm text-muted">{t("Hay ajustes sin guardar. Guárdalos o descártalos antes de salir.")}</p>
        <div class="mt-6 flex justify-end gap-3">
          <button type="button" class="weft-button weft-button--quiet" onclick={() => pendingLeave = null}>{t("Quedarse")}</button>
          <button type="button" class="weft-button" onclick={leaveDiscard}>{t("Descartar")}</button>
          <button type="submit" class="weft-button weft-button--primary">{t("Guardar")}</button>
        </div>
      </form>
    </dialog>
  {/if}
  {#if savingWorkspace}
    <dialog use:openDialog class="m-auto w-full max-w-md rounded-2xl bg-panel p-0 text-content backdrop:bg-black/50" oncancel={() => { savingWorkspace = false; renaming = null }}>
      <form class="w-full max-w-md rounded-2xl border border-content/15 bg-panel p-6" onsubmit={saveWorkspace}>
        <label for="workspace-name" class="text-lg font-semibold">{t("Guardar espacio")}</label>
        <input id="workspace-name" required bind:value={workspaceName} maxlength="80" class="mt-4 w-full rounded-lg border border-content/20 bg-surface px-3 py-2 outline-accent" />
        <p class="mt-2 text-xs text-muted">{t("Guarda las pestañas de este espacio, sus divisiones y directorios. Un nombre existente actualiza ese espacio.")}</p>
        <div class="mt-6 flex justify-end gap-3"><button type="button" class="weft-button weft-button--quiet" onclick={() => savingWorkspace = false}>{t("Cancelar")}</button><button class="weft-button weft-button--primary">{t("Guardar")}</button></div>
      </form>
    </dialog>
  {/if}
  {#if renaming !== null}
    <dialog use:openDialog class="m-auto w-full max-w-md rounded-2xl bg-panel p-0 text-content backdrop:bg-black/50" oncancel={() => { savingWorkspace = false; renaming = null }}>
      <form class="w-full max-w-md rounded-2xl border border-content/15 bg-panel p-6" onsubmit={saveName}>
        <label for="tab-name" class="text-lg font-semibold">{t("Nombre de pestaña")}</label>
        <input id="tab-name" bind:value={newName} maxlength="128" class="mt-4 w-full rounded-lg border border-content/20 bg-surface px-3 py-2 outline-accent" />
        <p class="mt-2 text-xs text-muted">{t("Un nombre vacío recupera el título del shell.")}</p>
        <div class="mt-6 flex justify-end gap-3"><button type="button" class="weft-button weft-button--quiet" onclick={() => renaming = null}>{t("Cancelar")}</button><button class="weft-button weft-button--primary">{t("Guardar")}</button></div>
      </form>
    </dialog>
  {/if}
  {#if transfer}
    <dialog use:openDialog class="m-auto w-full max-w-lg rounded-2xl bg-panel p-0 text-content backdrop:bg-black/50" oncancel={() => transfer = null}>
      <form class="grid gap-4 rounded-2xl border border-content/15 p-6" onsubmit={importAppearance}>
        <label for="appearance-toml" class="text-lg font-semibold">{transfer === 'import' ? t("Importar apariencia") : t("Exportar apariencia")}</label>
        <textarea id="appearance-toml" class="min-h-48 resize-y rounded-md border border-content/15 bg-surface p-3 font-mono"
          placeholder={t("Pega el TOML")} bind:value={transferText} readonly={transfer === 'export'} required></textarea>
        {#if transfer === 'import'}
          <label class="grid gap-2 text-muted">{t("O selecciona un archivo TOML")}
            <input type="file" accept=".toml,text/plain" onchange={async event => {
              const file = event.currentTarget.files?.[0]
              if (!file) return
              if (file.size > 64 * 1024) { transferError = 'El archivo supera los 64 KiB.'; return }
              try { transferText = await file.text(); transferError = '' }
              catch (reason) { transferError = String(reason) }
            }} />
          </label>
        {/if}
        {#if transferError}<p role="alert" class="text-red-400">{t(transferError)}</p>{/if}
        <div class="flex justify-end gap-3">
          <button type="button" class="weft-button weft-button--quiet" onclick={() => transfer = null}>{t("Cerrar")}</button>
          {#if transfer === 'import'}
            <button class="weft-button weft-button--primary">{t("Cargar vista previa")}</button>
          {:else if transferText}
            <button type="button" class="weft-button weft-button--primary" onclick={async () => {
              try { await navigator.clipboard.writeText(transferText); transfer = null; notice = 'TOML copiado' }
              catch (reason) { transferError = String(reason) }
            }}>{t("Copiar TOML")}</button>
          {/if}
        </div>
      </form>
    </dialog>
  {/if}
</div>
