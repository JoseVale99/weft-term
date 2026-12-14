<script lang="ts">
  import { repaintBand, terminalPollDelay } from './repaint'
  import PromptMenus from './PromptMenus.svelte'
  import { t } from './i18n.svelte'
  import { shortcutAction, shortcutKeyLabel, spacing, terminalFont, type Appearance } from './appearance'
  import { untrack } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { ClipboardPaste, Copy } from '@lucide/svelte'
  import { terminalPalette, type ThemePreset } from './themes'
  import { mergeRows, encodeTerminalKey, encodeTerminalMouse, encodeTerminalPaste, executeCommand, inputTerminal, currentNodeVersion, mouseActive, resizeTerminal, snapshotTerminal, selectionText, terminalLinkAt, type Cell, type CellPoint, type Snapshot } from './desktop'

  let {
    id,
    shortcuts,
    fontSize = 15,
    opacity = 1,
    fontFamily = '',
    cursor = 'underline',
    density = 'normal',
    themeName = 'weft-dark',
    customTheme,
    background = '#12151a',
    cursorColor,
    foreground = '#d6d9e0',
    focused = true,
    focusRequest = 0,
    prompt,
    branch,
    onRan,
    onFocus,
    onTitle,
    onDirectory,
    onExit,
  }: {
    id: number
    shortcuts: Appearance['desktop']['shortcuts']
    fontSize?: number
    /** Window background translucency from 0 to 1; text stays opaque. */
    opacity?: number
    fontFamily?: string
    cursor?: Appearance['desktop']['cursor']
    density?: Appearance['desktop']['density']
    themeName?: string
    customTheme?: ThemePreset
    background?: string
    cursorColor?: string
    foreground?: string
    focused?: boolean
    focusRequest?: number
    prompt?: Appearance["desktop"]
    branch?: string
    /** Called after a prompt choice ran, so cwd and git state refresh at once. */
    onRan?: () => void
    onFocus?: () => void
    onDirectory?: (cwd: string | null) => void
    onTitle?: (title: string) => void
    onExit?: () => void
  } = $props()

  let container: HTMLDivElement
  let caret: HTMLDivElement
  let canvas: HTMLCanvasElement
  let input = $state<HTMLTextAreaElement>()
  let clipboardMenu: HTMLDivElement
  let copyButton: HTMLButtonElement
  let pasteButton: HTMLButtonElement

  function openClipboardMenu(event: MouseEvent) {
    event.preventDefault()
    clipboardMenu.style.setProperty('--clipboard-x', `${event.clientX}px`)
    clipboardMenu.style.setProperty('--clipboard-y', `${event.clientY}px`)
    clipboardMenu.showPopover()
    const action = hasSelection ? copyButton : pasteButton
    action.focus({ preventScroll: true })
  }

  function clipboardAction(action: 'copy' | 'paste') {
    dismissClipboardMenu()
    input?.focus({ preventScroll: true })
    if (action === 'copy') void copySelection()
    else void pasteClipboard()
  }

  function dismissClipboardMenu() {
    clipboardMenu?.hidePopover()
  }

  function closeClipboardMenuOnEscape(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !clipboardMenu?.matches(':popover-open')) return
    event.preventDefault()
    dismissClipboardMenu()
    input?.focus({ preventScroll: true })
  }

  let error = $state('')
  let screenText = $state('')
  let scrollLabel = $state(0)
  // A shell with a heavy start-up file prints nothing for a while: say so.
  let ready = $state(false)
  let hasSelection = $state(false)
  let scrollOffset = 0
  let selection: { anchor: CellPoint; focus: CellPoint } | null = null
  let frozen: Snapshot | null = null
  let returnLive = () => {}
  let scrollBy = (_rows: number) => {}
  let clearSelection = () => {}
  let composing = false
  // Only prompt metadata needs to update the DOM. The grid is painted on canvas.
  let promptCwd = $state<string | null>(null)
  let exited = $state(false)
  let snapshot: Snapshot | null = null
  let inputQueue: Promise<void> = Promise.resolve()
  let wake = () => {}

  function write(text: string) {
    if (!text) return
    returnLive()
    if (snapshot?.exited) return
    const target = id
    inputQueue = inputQueue.then(async () => {
      if (target !== id) return
      await inputTerminal(target, text)
      if (target === id) wake()
    }).catch((reason: unknown) => { if (target === id) error = String(reason) })
  }

  async function copySelection() {
    const target = id
    const text = selection && frozen ? selectionText(frozen.lines, selection.anchor, selection.focus) : ''
    if (!text) return
    try { await navigator.clipboard.writeText(text) }
    catch (reason) { if (target === id) error = `No se pudo copiar: ${String(reason)}` }
  }

  async function pasteClipboard() {
    const target = id
    try {
      const text = await navigator.clipboard.readText()
      if (target === id && document.activeElement === input) {
        write(encodeTerminalPaste(text, snapshot?.bracketed_paste ?? false))
      }
    } catch (reason) {
      if (target === id) error = `No se pudo pegar: ${String(reason)}`
    }
  }

  function keydown(event: KeyboardEvent) {
    if (composing || event.isComposing || event.getModifierState('AltGraph')) return
    const action = shortcutAction(event, shortcuts)
    if (action === 'copy') {
      event.preventDefault()
      event.stopPropagation()
      void copySelection()
      return
    }
    if (action === 'paste') {
      event.preventDefault()
      event.stopPropagation()
      void pasteClipboard()
      return
    }
    if (action === 'scroll_up' || action === 'scroll_down') {
      event.preventDefault()
      event.stopPropagation()
      scrollBy((action === 'scroll_up' ? 1 : -1) * Math.max(1, (snapshot?.rows ?? 24) - 1))
      return
    }
    if ((action === 'return_live' && scrollOffset > 0) || (action === 'clear_selection' && hasSelection)) {
      event.preventDefault()
      event.stopPropagation()
      if (action === 'return_live') returnLive()
      else clearSelection()
      return
    }
    const encoded = encodeTerminalKey(event)
    if (encoded !== null) {
      event.preventDefault()
      event.stopPropagation()
      write(encoded)
    }
  }

  function commitInput() {
    if (composing || !input) return
    const text = input.value
    input.value = ''
    write(text)
  }

  function paste(event: ClipboardEvent) {
    const text = event.clipboardData?.getData('text/plain')
    if (text === undefined) return
    event.preventDefault()
    write(encodeTerminalPaste(text, snapshot?.bracketed_paste ?? false))
  }

  $effect(() => {
    if (focused && focusRequest >= 0) input?.focus({ preventScroll: true })
  })

  $effect(() => {
    const target = id
    const size = Math.max(8, Math.min(48, fontSize))
    const selectedTheme = themeName
    const palette = customTheme ? terminalPalette(customTheme) : undefined
    const font = terminalFont(fontFamily)
    const cursorShape = cursor
    const { padding, height: heightRatio } = spacing[density]
    const defaultBackground = background
    const defaultForeground = foreground
    // Read in the effect body so opacity changes re-run the draw setup.
    const backgroundAlpha = Math.max(0, Math.min(1, opacity))
    // Terminal translucency: background fills take the alpha, glyphs do not.
    const paint = (color: string, alpha: number) => {
      if (alpha >= 1) return color
      const hex = color.match(/^#([0-9a-f]{6}|[0-9a-f]{3})$/i)
      if (hex) {
        const digits = hex[1].length === 3 ? hex[1].split('').map(digit => digit + digit).join('') : hex[1]
        const value = Number.parseInt(digits, 16)
        return `rgba(${value >> 16 & 255}, ${value >> 8 & 255}, ${value & 255}, ${alpha})`
      }
      const channels = color.match(/^rgb\((\d+),\s*(\d+),\s*(\d+)\)$/)
      if (channels) return `rgba(${channels[1]}, ${channels[2]}, ${channels[3]}, ${alpha})`
      return color
    }
    const caretColor = cursorColor ?? foreground
    if (!container || !canvas) return
    const context = canvas.getContext('2d')
    if (!context) { error = 'No se pudo iniciar el render del terminal.'; return }
    let active = true
    let timer: ReturnType<typeof setTimeout> | undefined
    let revision: number | null = null
    let polling = false
    let wakeRequested = false
    let viewEpoch = 0
    let dragging = false
    let wheelRemainder = 0
    let title: string | undefined
    let cellWidth = size * 0.6
    const lineHeight = Math.ceil(size * heightRatio)
    const baseline = Math.round((lineHeight - size) / 2 + size * 0.82)
    let desiredSize: { cols: number; rows: number } | null = null
    let appliedSize = ''
    let resizing = false
    let resizeTimer: ReturnType<typeof setTimeout> | undefined
    let width = 0
    let height = 0
    if (snapshot?.id !== target) {
      snapshot = null
      promptCwd = null
      exited = false
      frozen = null
      selection = null
      hasSelection = false
      scrollOffset = 0
      scrollLabel = 0
      screenText = ''
      ready = false
      composing = false
      const field = untrack(() => input)
      if (field) field.value = ''
    }
    error = ''

    const rgb = (color: number[] | null, fallback: string) =>
      color ? `rgb(${color[0]}, ${color[1]}, ${color[2]})` : fallback
    const sameColor = (a: number[] | null, b: number[] | null) =>
      a === b || (a !== null && b !== null && a[0] === b[0] && a[1] === b[1] && a[2] === b[2])
    const sameStyle = (a: Cell, b: Cell) =>
      a.bold === b.bold && a.italic === b.italic && a.underline === b.underline &&
      sameColor(a.fg, b.fg) && sameColor(a.bg, b.bg)
    let renderedFor: Snapshot | null = null
    let appliedFont = ''
    const rowPaint = new WeakMap<Cell[], { text: string; paint: boolean }>()

    function paintInfo(cells: Cell[]) {
      const cached = rowPaint.get(cells)
      if (cached) return cached
      const text = cells.map(cell => cell.text).join('')
      const row = { text, paint: !!text.trim() || cells.some(cell => cell.bg !== null) }
      rowPaint.set(cells, row)
      return row
    }

    // Neighbouring cells that share a style paint as one run, so a frame costs a
    // handful of fillText calls instead of one per cell.
    function updateCaret() {
      caret.hidden = true
      if (!snapshot || snapshot.id !== target || !snapshot.cursor.visible || snapshot.exited || scrollOffset !== 0) return
      if (selection && (selection.anchor.row !== selection.focus.row || selection.anchor.column !== selection.focus.column)) return
      const x = padding + snapshot.cursor.x * cellWidth
      const y = padding + snapshot.cursor.y * lineHeight
      const alpha = document.activeElement === input ? 0.8 : 0.35
      caret.style.left = `${x}px`
      caret.style.top = `${cursorShape === 'underline' ? y + lineHeight - 2 : y}px`
      caret.style.width = `${cursorShape === 'bar' ? 2 : cellWidth}px`
      caret.style.height = `${cursorShape === 'underline' ? 2 : lineHeight}px`
      caret.style.backgroundColor = caretColor
      caret.style.opacity = String(cursorShape === 'block' ? alpha * 0.48 : alpha)
      caret.hidden = false
      if (input) {
        input.style.left = `${Math.max(padding, Math.min(x, width - padding))}px`
        input.style.top = `${Math.max(padding, Math.min(y, height - lineHeight))}px`
      }
    }

    function draw(incremental = false) {
      if (!active || !context) return
      if (document.hidden) return
      updateCaret()
      const view = frozen ?? snapshot
      const dpr = window.devicePixelRatio || 1
      const pixelWidth = Math.max(1, Math.round(width * dpr))
      const pixelHeight = Math.max(1, Math.round(height * dpr))
      if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
        incremental = false
        canvas.width = pixelWidth
        canvas.height = pixelHeight
      }
      context.setTransform(dpr, 0, 0, dpr, 0, 0)
      let start = 0
      let end = view?.lines.length ?? 0
      if (incremental && view && renderedFor && !selection && !frozen && view.cols === renderedFor.cols) {
        const band = repaintBand(renderedFor.lines, view.lines)
        if (!band) { renderedFor = view; return }
        start = band.start
        end = band.end
      }
      const partial = start > 0 || end < (view?.lines.length ?? 0)
      if (partial) {
        const top = start ? Math.floor((padding + start * lineHeight) * dpr) / dpr : 0
        const bottom = end === view?.lines.length ? height : Math.ceil((padding + end * lineHeight) * dpr) / dpr
        context.save()
        context.beginPath()
        context.rect(0, top, width, bottom - top)
        context.clip()
      }
      // Compositing over previous frames would bake the old opacity in, so
      // clear the canvas before painting.
      context.clearRect(0, 0, width, height)
      // The shared workbench glass already paints the terminal background at
      // the app opacity; filling it here too would compound the two layers and
      // make the terminal darker than the rest of the app.
      if (backgroundAlpha >= 1) {
        context.fillStyle = defaultBackground
        context.fillRect(0, 0, width, height)
      }
      context.textBaseline = 'alphabetic'
      appliedFont = ''
      if (!view || view.id !== target) return
      // The accessible copy only changes with the view itself, not on every redraw.
      if (view !== renderedFor) {
        renderedFor = view
        screenText = view.lines.map(line => paintInfo(line).text).join('\n')
      }
      const anchor = selection ? selection.anchor.row * view.cols + selection.anchor.column : 0
      const focus = selection ? selection.focus.row * view.cols + selection.focus.column : 0
      const selectionStart = Math.min(anchor, focus)
      const selectionEnd = Math.max(anchor, focus)
      for (let row = Math.max(0, start - 1); row < Math.min(view.lines.length, end + 1); row++) {
        const cells = view.lines[row]
        if (!paintInfo(cells).paint) continue
        const y = padding + row * lineHeight
        for (let column = 0; column < cells.length;) {
          const background = cells[column].bg
          let end = column + 1
          while (end < cells.length && sameColor(cells[end].bg, background)) end++
          if (background) {
            context.fillStyle = paint(rgb(background, defaultBackground), backgroundAlpha)
            context.fillRect(padding + column * cellWidth, y, (end - column) * cellWidth, lineHeight)
          }
          column = end
        }
        for (let column = 0; column < cells.length;) {
          const first = cells[column]
          let end = column + 1
          while (end < cells.length && sameStyle(cells[end], first)) end++
          let text = ''
          for (let index = column; index < end; index++) text += cells[index].text
          if (text.trim()) {
            const style = `${first.italic ? 'italic ' : ''}${first.bold ? 'bold ' : ''}${size}px ${font}`
            if (style !== appliedFont) { context.font = style; appliedFont = style }
            const x = padding + column * cellWidth
            context.fillStyle = rgb(first.fg, defaultForeground)
            context.fillText(text, x, y + baseline)
            if (first.underline) context.fillRect(x, y + baseline + 2, (end - column) * cellWidth, 1)
          }
          column = end
        }
      }
      if (selection && selectionStart !== selectionEnd) {
        const firstRow = Math.min(selection.anchor.row, selection.focus.row)
        const lastRow = Math.min(view.lines.length - 1, Math.max(selection.anchor.row, selection.focus.row))
        context.fillStyle = defaultForeground
        context.globalAlpha = 0.25
        for (let row = firstRow; row <= lastRow; row++) {
          const cells = view.lines[row]
          for (let column = 0; column < cells.length; column++) {
            const cell = cells[column]
            if (cell.wide === 0) continue
            const span = cell.wide === 2 ? 2 : 1
            const index = row * view.cols + column
            if (index < selectionEnd && index + span > selectionStart) {
              context.fillRect(padding + column * cellWidth, padding + row * lineHeight, cellWidth * span, lineHeight)
            }
          }
        }
        context.globalAlpha = 1
      }
      if (partial) context.restore()
    }

    async function applyResize() {
      if (resizing) return
      resizing = true
      try {
        while (active && desiredSize && resizeTimer === undefined) {
          const next = desiredSize
          desiredSize = null
          const key = `${next.cols}:${next.rows}`
          if (key === appliedSize) continue
          await resizeTerminal(target, next.cols, next.rows)
          if (!active || target !== id) return
          appliedSize = key
          clearSelection()
          viewEpoch += 1
          revision = null
        }
      } catch (reason) {
        if (active) error = String(reason)
      } finally { resizing = false }
    }

    function measure() {
      if (!active || !context) return
      const bounds = container.getBoundingClientRect()
      width = bounds.width
      height = bounds.height
      if (width <= 0 || height <= 0) return
      context.font = `${size}px ${font}`
      cellWidth = context.measureText('M').width || size * 0.6
      desiredSize = {
        cols: Math.max(2, Math.min(300, Math.floor((width - padding * 2) / cellWidth))),
        rows: Math.max(1, Math.min(160, Math.floor((height - padding * 2) / lineHeight))),
      }
      clearTimeout(resizeTimer)
      if (!appliedSize && !resizing) {
        resizeTimer = undefined
        void applyResize()
      } else {
        // Repaint immediately, but send only the settled size to the PTY.
        resizeTimer = setTimeout(() => {
          resizeTimer = undefined
          void applyResize()
        }, 80)
      }
      draw()
    }

    async function poll() {
      if (!active) return
      if (polling) { wakeRequested = true; return }
      polling = true
      // The host blocks until the screen changes, so an unchanged reply means
      // it already waited: retry at once instead of adding a second delay.
      let delay = 0
      try {
        const epoch = viewEpoch
        const requestedScroll = scrollOffset
        const next = await snapshotTerminal(target, revision, requestedScroll, selectedTheme, 200, palette)
        if (!active || target !== id) return
        if (epoch !== viewEpoch) {
          wakeRequested = true
        } else if (next) {
          const before = snapshot
          snapshot = { ...next, lines: mergeRows(next, before?.lines) }
          if (next.error) error = next.error
          scrollOffset = next.scroll ?? Math.min(scrollOffset, next.history_len)
          scrollLabel = scrollOffset
          revision = next.revision
          if (!before || next.cwd !== before.cwd) {
            promptCwd = next.cwd
            onDirectory?.(next.cwd)
          }
          if (next.title !== title) { title = next.title; onTitle?.(next.title) }
          if (next.exited && !exited) { exited = true; onExit?.() }
          if (!ready && snapshot.lines.some((line) => line.some((cell) => cell.text.trim() !== ''))) ready = true
          draw(true)
          delay = 8
        }
      } catch (reason) {
        if (active) error = String(reason)
        delay = 1000
      }
      polling = false
      if (active) {
        if (timer) clearTimeout(timer)
        timer = setTimeout(poll, terminalPollDelay(document.hidden, wakeRequested, delay))
        wakeRequested = false
      }
    }

    wake = () => {
      for (const animation of caret.getAnimations()) animation.currentTime = 0
      if (timer) clearTimeout(timer)
      void poll()
    }
    clearSelection = () => {
      if (!selection && !frozen) return
      selection = null
      frozen = null
      hasSelection = false
      dragging = false
      draw()
    }
    function setScroll(offset: number) {
      clearSelection()
      const next = Math.max(0, Math.min(snapshot?.history_len ?? 0, offset))
      if (next === scrollOffset) return
      scrollOffset = next
      scrollLabel = next
      revision = null
      viewEpoch += 1
      wake()
    }
    scrollBy = (rows) => setScroll(scrollOffset + rows)
    returnLive = () => setScroll(0)

    function point(event: MouseEvent, round = Math.round): CellPoint {
      const bounds = canvas.getBoundingClientRect()
      const view = frozen ?? snapshot
      return {
        column: Math.max(0, Math.min(view?.cols ?? 0, round((event.clientX - bounds.left - padding) / cellWidth))),
        row: Math.max(0, Math.min((view?.rows ?? 1) - 1, Math.floor((event.clientY - bounds.top - padding) / lineHeight))),
      }
    }
    function linkUnderPointer(event: MouseEvent) {
      if ((!event.ctrlKey && !event.metaKey) || event.altKey || event.shiftKey) return
      const view = frozen ?? snapshot
      if (view) return terminalLinkAt(view.lines, view.wraps, point(event, Math.floor))
    }

    function openLink(event: MouseEvent) {
      const address = linkUnderPointer(event)
      if (!address) return
      event.preventDefault()
      void invoke('open_terminal_url', { address }).catch(reason => { error = String(reason) })
    }

    // xterm mouse tracking: while the program listens, clicks, drags and the
    // wheel are reports, not selection or scrollback. Shift keeps them local.
    const mouseLive = () => !!(snapshot && !snapshot.exited && scrollOffset === 0 && mouseActive(snapshot.mouse))
    let forwardedButton: number | null = null
    function forwardMouse(event: PointerEvent | WheelEvent, action: 'press' | 'release' | 'motion', button: number, at: CellPoint) {
      if (!mouseLive()) return false
      const mode = snapshot?.mouse
      if (!mode) return false
      write(encodeTerminalMouse({ button, action, motion: action === 'motion' && button !== 3, shift: event.shiftKey, alt: event.altKey, ctrl: event.ctrlKey }, at.column, at.row, mode.sgr))
      return true
    }
    function pointerdown(event: PointerEvent) {
      if (event.button !== 0 || !snapshot || linkUnderPointer(event)) return
      if (mouseLive() && !event.shiftKey) {
        event.preventDefault()
        input?.focus({ preventScroll: true })
        const at = point(event)
        if (forwardMouse(event, 'press', event.button, at)) {
          forwardedButton = event.button
          canvas.setPointerCapture(event.pointerId)
        }
        return
      }
      event.preventDefault()
      input?.focus({ preventScroll: true })
      frozen = snapshot
      const anchor = point(event)
      selection = { anchor, focus: anchor }
      dragging = true
      canvas.setPointerCapture(event.pointerId)
      draw()
    }
    function pointermove(event: PointerEvent) {
      if (!dragging || !selection) {
        canvas.style.cursor = linkUnderPointer(event) ? 'pointer' : ''
        return
      }
      if (forwardedButton !== null) {
        // Modes 1002/1003 want motion while a button is held; 1000 does not.
        const mode = snapshot?.mouse
        if (mode && (mode.drag || mode.any)) forwardMouse(event, 'motion', forwardedButton, point(event))
        return
      }
      selection.focus = point(event)
      hasSelection = selectionText(frozen?.lines ?? [], selection.anchor, selection.focus).length > 0
      draw()
    }
    function pointerup(event: PointerEvent) {
      if (forwardedButton !== null) {
        forwardMouse(event, 'release', forwardedButton, point(event))
        forwardedButton = null
        if (canvas.hasPointerCapture(event.pointerId)) canvas.releasePointerCapture(event.pointerId)
        return
      }
      if (!dragging) return
      pointermove(event)
      dragging = false
      if (canvas.hasPointerCapture(event.pointerId)) canvas.releasePointerCapture(event.pointerId)
      if (!hasSelection) clearSelection()
    }
    function wheel(event: WheelEvent) {
      if (event.ctrlKey || event.metaKey || !snapshot) return
      event.preventDefault()
      const lines = event.deltaMode === 1 ? event.deltaY : event.deltaMode === 2 ? event.deltaY * snapshot.rows : event.deltaY / lineHeight
      // A listening program gets wheel reports; Shift keeps local scrollback.
      if (mouseLive() && !event.shiftKey) {
        const at = point(event)
        const button = lines > 0 ? 64 : 65
        forwardMouse(event, 'press', button, at)
        forwardMouse(event, 'release', button, at)
        return
      }
      wheelRemainder += lines
      const steps = Math.trunc(wheelRemainder)
      if (steps !== 0) {
        wheelRemainder -= steps
        scrollBy(-steps)
      }
    }
    canvas.addEventListener('click', openLink)
    canvas.addEventListener('pointerdown', pointerdown)
    canvas.addEventListener('pointermove', pointermove)
    canvas.addEventListener('pointerup', pointerup)
    canvas.addEventListener('pointercancel', pointerup)
    canvas.addEventListener('wheel', wheel, { passive: false })
    function visibilityChanged() {
      if (document.hidden) {
        // Drop the backing store, keeping the latest snapshot and selection.
        canvas.width = 0
        renderedFor = null
      } else {
        draw()
        wake()
      }
    }
    document.addEventListener('visibilitychange', visibilityChanged)
    const observer = new ResizeObserver(measure)
    observer.observe(container)
    window.addEventListener('resize', measure)
    const field = input
    field?.addEventListener('focus', updateCaret)
    field?.addEventListener('blur', updateCaret)
    measure()
    void document.fonts.ready.then(() => { if (active) measure() })
    void poll()
    return () => {
      active = false
      wake = () => {}
      scrollBy = () => {}
      returnLive = () => {}
      clearSelection = () => {}
      canvas.removeEventListener('click', openLink)
      canvas.removeEventListener('pointerdown', pointerdown)
      canvas.removeEventListener('pointermove', pointermove)
      canvas.removeEventListener('pointerup', pointerup)
      canvas.removeEventListener('pointercancel', pointerup)
      canvas.removeEventListener('wheel', wheel)
      if (timer) clearTimeout(timer)
      clearTimeout(resizeTimer)
      observer.disconnect()
      document.removeEventListener('visibilitychange', visibilityChanged)
      window.removeEventListener('resize', measure)
      field?.removeEventListener('focus', updateCaret)
      field?.removeEventListener('blur', updateCaret)
    }
  })
</script>

<svelte:window onpointerdown={event => { if (!clipboardMenu?.contains(event.target as Node)) dismissClipboardMenu() }}
  onkeydown={closeClipboardMenuOnEscape} />

<div class="flex h-full min-h-0 min-w-0 flex-col">
<div bind:this={container} class="relative flex-1 w-full min-h-0 min-w-0 overflow-hidden" role="group" aria-label={t("Sesión de terminal")} onpointerdown={event => { if (!clipboardMenu.contains(event.target as Node)) input?.focus({ preventScroll: true }) }}
  oncontextmenu={openClipboardMenu}>
  <div bind:this={caret} hidden aria-hidden="true" class="pointer-events-none absolute z-10 weft-terminal-caret"></div>
  <canvas bind:this={canvas} class="block h-full w-full cursor-text touch-none select-none" aria-hidden="true"></canvas>
  <div bind:this={clipboardMenu} popover="manual" data-terminal-clipboard aria-label={t("Portapapeles de la terminal")}
    class="fixed inset-auto m-0 w-36 rounded-lg border border-content/20 bg-panel p-1 text-content shadow-lg"
    style="left: clamp(0.5rem, var(--clipboard-x, 0px), calc(100vw - 9.5rem)); top: clamp(0.5rem, var(--clipboard-y, 0px), calc(100dvh - 5.5rem))">
    <button bind:this={copyButton} type="button" class="weft-button weft-button--quiet w-full justify-start"
      disabled={!hasSelection} onclick={() => clipboardAction('copy')}><Copy size={15} aria-hidden="true" /> {t("Copiar")}</button>
    <button bind:this={pasteButton} type="button" class="weft-button weft-button--quiet w-full justify-start"
      onclick={() => clipboardAction('paste')}><ClipboardPaste size={15} aria-hidden="true" /> {t("Pegar")}</button>
  </div>
  <textarea data-terminal-input
    bind:this={input}
    class="absolute h-[22px] w-[2px] resize-none overflow-hidden border-0 bg-transparent p-0 text-transparent caret-transparent opacity-[0.01] outline-none"
    aria-label={t("Entrada del terminal")}
    aria-describedby={`terminal-help-${id}`}
    autocapitalize="off" autocomplete="off" autocorrect="off" spellcheck={false}
    onfocus={onFocus}
    onkeydown={keydown}
    oninput={(event) => { if (!(event instanceof InputEvent) || !event.isComposing) commitInput() }}
    oncompositionstart={() => { composing = true }}
    oncompositionend={() => { composing = false; queueMicrotask(commitInput) }}
    onpaste={paste}
  ></textarea>
  <p id={`terminal-help-${id}`} class="sr-only">{t("Terminal conectado al shell. Escribe comandos y pulsa Enter. Las flechas, Tab y combinaciones Control se envían al proceso activo. Arrastra para seleccionar. Usa clic derecho y Copiar, o pulsa Ctrl / Cmd + Shift +")} {t(shortcutKeyLabel(shortcuts.copy))}{t(". Usa clic derecho y Pegar para insertar texto del portapapeles. Ctrl o Cmd más clic abre una dirección web.")}</p>
  <pre class="sr-only" aria-label={t("Contenido del terminal")}>{screenText}</pre>
  {#if !ready && !exited}
    <p class="absolute bottom-3 left-3 rounded-md bg-black/50 px-2.5 py-1 text-xs text-muted" role="status">{t("Iniciando el shell…")}</p>
  {/if}
  {#if scrollLabel > 0 || hasSelection}
    <div class="absolute right-3 bottom-3 flex gap-3 rounded-md bg-black/70 px-3 py-1.5 text-xs text-white">
      {#if hasSelection}<span>{t("Selección · Clic derecho o Ctrl/Cmd + Shift +")} {t(shortcutKeyLabel(shortcuts.copy))} {t("para copiar")}</span>{/if}
      {#if scrollLabel > 0}<button class="cursor-pointer underline underline-offset-2" onclick={() => returnLive()}>{t("Historial ·")} {scrollLabel} {t("líneas ·")} {t(shortcutKeyLabel(shortcuts.return_live))} {t("volver")}</button>{/if}
    </div>
  {/if}
  {#if error}<p class="absolute right-3 bottom-3 left-3 rounded-lg border border-red-400/40 bg-red-950 px-3.5 py-2.5 text-[13px] leading-relaxed break-words text-red-200" role="alert">{t(error)}</p>{/if}
</div>
{#if ready && focused && !exited && prompt?.terminal_context && ((!prompt.prompt_hide_directory && promptCwd) || (!prompt.prompt_hide_git && branch) || prompt.prompt_node)}
  <PromptMenus {id} cwd={promptCwd} {branch} nodeVersion={currentNodeVersion(screenText)}
    showDirectory={!prompt.prompt_hide_directory} showBranch={!prompt.prompt_hide_git} showNode={prompt.prompt_node}
    run={(keys: string[]) => {
      input?.focus({ preventScroll: true })
      for (const chunk of keys) write(chunk)
      // A choice can switch branches or versions: refresh the context soon.
      setTimeout(() => onRan?.(), 400)
      setTimeout(() => onRan?.(), 1500)
    }} />
{/if}
</div>
