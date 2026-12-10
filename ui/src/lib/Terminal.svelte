<script lang="ts">
  import { spacing, terminalFont, type Appearance } from './appearance'
  import { untrack } from 'svelte'
  import { Copy } from '@lucide/svelte'
  import { terminalPalette, type ThemePreset } from './themes'
  import { encodeTerminalKey, encodeTerminalPaste, inputTerminal, resizeTerminal, snapshotTerminal, selectionText, type Cell, type CellPoint, type Snapshot } from './desktop'

  let {
    id,
    fontSize = 15,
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
    onFocus,
    onTitle,
    onDirectory,
    onExit,
  }: {
    id: number
    fontSize?: number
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
    onFocus?: () => void
    onDirectory?: (cwd: string | null) => void
    onTitle?: (title: string) => void
    onExit?: () => void
  } = $props()

  let container: HTMLDivElement
  let canvas: HTMLCanvasElement
  let input = $state<HTMLTextAreaElement>()
  let copyMenu: HTMLDivElement
  let copyButton: HTMLButtonElement

  function openCopyMenu(event: MouseEvent) {
    event.preventDefault()
    if (!hasSelection) return
    copyMenu.style.setProperty('--copy-x', `${event.clientX}px`)
    copyMenu.style.setProperty('--copy-y', `${event.clientY}px`)
    copyMenu.showPopover()
    copyButton.focus({ preventScroll: true })
  }

  function copyFromMenu() {
    void copySelection()
    dismissCopyMenu()
    input?.focus({ preventScroll: true })
  }
  function dismissCopyMenu() {
    copyMenu?.hidePopover()
  }

  function closeCopyMenuOnEscape(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !copyMenu?.matches(':popover-open')) return
    event.preventDefault()
    dismissCopyMenu()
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
    if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.code === 'KeyC') {
      event.preventDefault()
      event.stopPropagation()
      void copySelection()
      return
    }
    if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.code === 'KeyV') {
      event.preventDefault()
      event.stopPropagation()
      void pasteClipboard()
      return
    }
    if (event.shiftKey && ['PageUp', 'PageDown'].includes(event.key)) {
      event.preventDefault()
      event.stopPropagation()
      scrollBy((event.key === 'PageUp' ? 1 : -1) * Math.max(1, (snapshot?.rows ?? 24) - 1))
      return
    }
    if ((event.key === 'End' && scrollOffset > 0) || (event.key === 'Escape' && hasSelection)) {
      event.preventDefault()
      event.stopPropagation()
      if (event.key === 'End') returnLive()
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
    let exited = false
    let title: string | undefined
    let cellWidth = size * 0.6
    const lineHeight = Math.ceil(size * heightRatio)
    const baseline = Math.round((lineHeight - size) / 2 + size * 0.82)
    let desiredSize: { cols: number; rows: number } | null = null
    let appliedSize = ''
    let resizing = false
    let width = 0
    let height = 0
    if (snapshot?.id !== target) {
      snapshot = null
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
    function draw() {
      if (!active || !context) return
      const dpr = window.devicePixelRatio || 1
      const pixelWidth = Math.max(1, Math.round(width * dpr))
      const pixelHeight = Math.max(1, Math.round(height * dpr))
      if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
        canvas.width = pixelWidth
        canvas.height = pixelHeight
      }
      context.setTransform(dpr, 0, 0, dpr, 0, 0)
      context.fillStyle = defaultBackground
      context.fillRect(0, 0, width, height)
      context.textBaseline = 'alphabetic'
      appliedFont = ''
      const view = frozen ?? snapshot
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
      for (let row = 0; row < view.lines.length; row++) {
        const cells = view.lines[row]
        if (!paintInfo(cells).paint) continue
        const y = padding + row * lineHeight
        for (let column = 0; column < cells.length;) {
          const background = cells[column].bg
          let end = column + 1
          while (end < cells.length && sameColor(cells[end].bg, background)) end++
          if (background) {
            context.fillStyle = rgb(background, defaultBackground)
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
      if (snapshot && snapshot.cursor.visible && !snapshot.exited && scrollOffset === 0 && selectionStart === selectionEnd) {
        const x = padding + snapshot.cursor.x * cellWidth
        const y = padding + snapshot.cursor.y * lineHeight
        context.fillStyle = caretColor
        context.globalAlpha = document.activeElement === input ? 0.8 : 0.35
        if (cursorShape === 'bar') context.fillRect(x, y, 2, lineHeight)
        else if (cursorShape === 'block') {
          context.globalAlpha *= 0.48
          context.fillRect(x, y, cellWidth, lineHeight)
        } else context.fillRect(x, y + lineHeight - 2, cellWidth, 2)
        context.globalAlpha = 1
        if (input) {
          input.style.left = `${Math.max(padding, Math.min(x, width - padding))}px`
          input.style.top = `${Math.max(padding, Math.min(y, height - lineHeight))}px`
        }
      }
    }

    async function applyResize() {
      if (resizing) return
      resizing = true
      try {
        while (active && desiredSize) {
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
      void applyResize()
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
          snapshot = { ...next, lines: next.lines.map((line, row) => line ?? before?.lines[row] ?? []) }
          if (next.error) error = next.error
          scrollOffset = next.scroll ?? Math.min(scrollOffset, next.history_len)
          scrollLabel = scrollOffset
          revision = next.revision
          if (!before || next.cwd !== before.cwd) onDirectory?.(next.cwd)
          if (next.title !== title) { title = next.title; onTitle?.(next.title) }
          if (next.exited && !exited) { exited = true; onExit?.() }
          if (!ready && snapshot.lines.some((line) => line.some((cell) => cell.text.trim() !== ''))) ready = true
          draw()
          delay = 8
        }
      } catch (reason) {
        if (active) error = String(reason)
        delay = 1000
      }
      polling = false
      if (active) {
        if (timer) clearTimeout(timer)
        timer = setTimeout(poll, wakeRequested ? 0 : delay)
        wakeRequested = false
      }
    }

    wake = () => {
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

    function point(event: PointerEvent): CellPoint {
      const bounds = canvas.getBoundingClientRect()
      const view = frozen ?? snapshot
      return {
        column: Math.max(0, Math.min(view?.cols ?? 0, Math.round((event.clientX - bounds.left - padding) / cellWidth))),
        row: Math.max(0, Math.min((view?.rows ?? 1) - 1, Math.floor((event.clientY - bounds.top - padding) / lineHeight))),
      }
    }
    function pointerdown(event: PointerEvent) {
      if (event.button !== 0 || !snapshot) return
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
      if (!dragging || !selection) return
      selection.focus = point(event)
      hasSelection = selectionText(frozen?.lines ?? [], selection.anchor, selection.focus).length > 0
      draw()
    }
    function pointerup(event: PointerEvent) {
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
      wheelRemainder += lines
      const steps = Math.trunc(wheelRemainder)
      if (steps !== 0) {
        wheelRemainder -= steps
        scrollBy(-steps)
      }
    }
    canvas.addEventListener('pointerdown', pointerdown)
    canvas.addEventListener('pointermove', pointermove)
    canvas.addEventListener('pointerup', pointerup)
    canvas.addEventListener('pointercancel', pointerup)
    canvas.addEventListener('wheel', wheel, { passive: false })
    const observer = new ResizeObserver(measure)
    observer.observe(container)
    window.addEventListener('resize', measure)
    const field = input
    field?.addEventListener('focus', draw)
    field?.addEventListener('blur', draw)
    measure()
    void document.fonts.ready.then(() => { if (active) measure() })
    void poll()
    return () => {
      active = false
      wake = () => {}
      scrollBy = () => {}
      returnLive = () => {}
      clearSelection = () => {}
      canvas.removeEventListener('pointerdown', pointerdown)
      canvas.removeEventListener('pointermove', pointermove)
      canvas.removeEventListener('pointerup', pointerup)
      canvas.removeEventListener('pointercancel', pointerup)
      canvas.removeEventListener('wheel', wheel)
      if (timer) clearTimeout(timer)
      observer.disconnect()
      window.removeEventListener('resize', measure)
      field?.removeEventListener('focus', draw)
      field?.removeEventListener('blur', draw)
    }
  })
</script>

<svelte:window onpointerdown={event => { if (!copyMenu?.contains(event.target as Node)) dismissCopyMenu() }}
  onkeydown={closeCopyMenuOnEscape} />

<div bind:this={container} class="relative h-full w-full min-h-0 min-w-0 overflow-hidden" role="group" aria-label="Sesión de terminal" onpointerdown={event => { if (!copyMenu.contains(event.target as Node)) input?.focus({ preventScroll: true }) }}
  oncontextmenu={openCopyMenu}>
  <canvas bind:this={canvas} class="block h-full w-full cursor-text touch-none select-none" aria-hidden="true"></canvas>
  <div bind:this={copyMenu} popover="manual" data-terminal-copy aria-label="Acciones de selección"
    class="fixed inset-auto m-0 w-36 rounded-lg border border-content/20 bg-panel p-1 text-content shadow-lg"
    style="left: clamp(0.5rem, var(--copy-x, 0px), calc(100vw - 9.5rem)); top: clamp(0.5rem, var(--copy-y, 0px), calc(100dvh - 3.5rem))">
    <button bind:this={copyButton} type="button" class="flex w-full items-center gap-2 rounded-md px-3 py-2 text-left text-sm hover:bg-content/10 focus-visible:outline-accent"
      onclick={copyFromMenu}><Copy size={15} aria-hidden="true" /> Copiar</button>
  </div>
  <textarea data-terminal-input
    bind:this={input}
    class="absolute h-[22px] w-[2px] resize-none overflow-hidden border-0 bg-transparent p-0 text-transparent caret-transparent opacity-[0.01] outline-none"
    aria-label="Entrada del terminal"
    aria-describedby={`terminal-help-${id}`}
    autocapitalize="off" autocomplete="off" autocorrect="off" spellcheck={false}
    onfocus={onFocus}
    onkeydown={keydown}
    oninput={(event) => { if (!(event instanceof InputEvent) || !event.isComposing) commitInput() }}
    oncompositionstart={() => { composing = true }}
    oncompositionend={() => { composing = false; queueMicrotask(commitInput) }}
    onpaste={paste}
  ></textarea>
  <p id={`terminal-help-${id}`} class="sr-only">Terminal conectado al shell. Escribe comandos y pulsa Enter. Las flechas, Tab y combinaciones Control se envían al proceso activo. Arrastra para seleccionar. Usa clic derecho y Copiar, o pulsa Control Shift C. Shift PageUp y PageDown recorren el historial y End vuelve a la salida actual.</p>
  <pre class="sr-only" aria-label="Contenido del terminal">{screenText}</pre>
  {#if !ready}
    <p class="absolute bottom-3 left-3 rounded-md bg-black/50 px-2.5 py-1 text-xs text-muted" role="status">Iniciando el shell…</p>
  {/if}
  {#if scrollLabel > 0 || hasSelection}
    <div class="absolute right-3 bottom-3 flex gap-3 rounded-md bg-black/70 px-3 py-1.5 text-xs text-white">
      {#if hasSelection}<span>Selección · Clic derecho o Ctrl-Shift-C para copiar</span>{/if}
      {#if scrollLabel > 0}<button class="cursor-pointer underline underline-offset-2" onclick={() => returnLive()}>Historial · {scrollLabel} líneas · End volver</button>{/if}
    </div>
  {/if}
  {#if error}<p class="absolute right-3 bottom-3 left-3 rounded-lg border border-red-400/40 bg-red-950 px-3.5 py-2.5 text-[13px] leading-relaxed break-words text-red-200" role="alert">{error}</p>{/if}
</div>
