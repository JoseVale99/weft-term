<script lang="ts">
  import { encodeTerminalKey, encodeTerminalPaste, inputTerminal, resizeTerminal, snapshotTerminal, type Snapshot } from './desktop'

  let {
    id,
    fontSize = 15,
    background = '#12151a',
    foreground = '#d6d9e0',
    onTitle,
    onExit,
  }: {
    id: number
    fontSize?: number
    background?: string
    foreground?: string
    onTitle?: (title: string) => void
    onExit?: () => void
  } = $props()

  let container: HTMLDivElement
  let canvas: HTMLCanvasElement
  let input: HTMLTextAreaElement
  let error = $state('')
  let screenText = $state('')
  let composing = false
  let snapshot: Snapshot | null = null
  let inputQueue: Promise<void> = Promise.resolve()
  let wake = () => {}
  const padding = 12

  function write(text: string) {
    if (!text || snapshot?.exited) return
    const target = id
    inputQueue = inputQueue.then(async () => {
      if (target !== id) return
      await inputTerminal(target, text)
      if (target === id) wake()
    }).catch((reason: unknown) => { if (target === id) error = String(reason) })
  }

  function keydown(event: KeyboardEvent) {
    if (composing || event.isComposing || event.getModifierState('AltGraph')) return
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
    const target = id
    const size = Math.max(8, Math.min(48, fontSize))
    const defaultBackground = background
    const defaultForeground = foreground
    if (!container || !canvas) return
    const context = canvas.getContext('2d')
    if (!context) { error = 'No se pudo iniciar el render del terminal.'; return }
    let active = true
    let timer: ReturnType<typeof setTimeout> | undefined
    let revision: number | null = null
    let polling = false
    let wakeRequested = false
    let exited = false
    let title: string | undefined
    let cellWidth = size * 0.6
    const lineHeight = Math.ceil(size * 1.45)
    let desiredSize: { cols: number; rows: number } | null = null
    let appliedSize = ''
    let resizing = false
    let width = 0
    let height = 0
    if (snapshot?.id !== target) {
      snapshot = null
      screenText = ''
      composing = false
      if (input) input.value = ''
    }
    error = ''

    const rgb = (color: number[] | null, fallback: string) =>
      color ? `rgb(${color[0]}, ${color[1]}, ${color[2]})` : fallback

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
      if (!snapshot || snapshot.id !== target) return
      for (let row = 0; row < snapshot.lines.length; row++) {
        const cells = snapshot.lines[row]
        for (let column = 0; column < cells.length; column++) {
          const cell = cells[column]
          if (cell.wide === 0) continue
          const x = padding + column * cellWidth
          const y = padding + row * lineHeight
          const span = cell.wide === 2 ? 2 : 1
          context.fillStyle = rgb(cell.bg, defaultBackground)
          context.fillRect(x, y, cellWidth * span, lineHeight)
          context.save()
          context.beginPath()
          context.rect(x, y, cellWidth * span, lineHeight)
          context.clip()
          context.fillStyle = rgb(cell.fg, defaultForeground)
          context.font = `${cell.italic ? 'italic ' : ''}${cell.bold ? 'bold ' : ''}${size}px ui-monospace, "DejaVu Sans Mono", monospace`
          context.fillText(cell.text, x, y + size)
          if (cell.underline) context.fillRect(x, y + size + 2, cellWidth * span, 1)
          context.restore()
        }
      }
      if (snapshot.cursor.visible && !snapshot.exited) {
        const x = padding + snapshot.cursor.x * cellWidth
        const y = padding + snapshot.cursor.y * lineHeight
        context.fillStyle = defaultForeground
        context.globalAlpha = document.activeElement === input ? 0.8 : 0.35
        context.fillRect(x, y + lineHeight - 2, cellWidth, 2)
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
      context.font = `${size}px ui-monospace, "DejaVu Sans Mono", monospace`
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
      let delay = 250
      try {
        const next = await snapshotTerminal(target, revision)
        if (!active || target !== id) return
        if (next) {
          snapshot = next
          revision = next.revision
          screenText = next.lines.map((line) => line.map((cell) => cell.text).join('')).join('\n')
          if (next.title !== title) { title = next.title; onTitle?.(next.title) }
          if (next.exited && !exited) { exited = true; onExit?.() }
          draw()
          delay = 32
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
    const observer = new ResizeObserver(measure)
    observer.observe(container)
    window.addEventListener('resize', measure)
    input?.addEventListener('focus', draw)
    input?.addEventListener('blur', draw)
    measure()
    void document.fonts.ready.then(() => { if (active) measure() })
    void poll()
    input?.focus({ preventScroll: true })
    return () => {
      active = false
      wake = () => {}
      if (timer) clearTimeout(timer)
      observer.disconnect()
      window.removeEventListener('resize', measure)
      input?.removeEventListener('focus', draw)
      input?.removeEventListener('blur', draw)
    }
  })
</script>

<div bind:this={container} class="terminal-viewport" role="group" aria-label="Sesión de terminal" onpointerdown={() => input?.focus({ preventScroll: true })}>
  <canvas bind:this={canvas} aria-hidden="true"></canvas>
  <textarea
    bind:this={input}
    aria-label="Entrada del terminal"
    aria-describedby={`terminal-help-${id}`}
    autocapitalize="off" autocomplete="off" autocorrect="off" spellcheck={false}
    onkeydown={keydown}
    oninput={(event) => { if (!(event instanceof InputEvent) || !event.isComposing) commitInput() }}
    oncompositionstart={() => { composing = true }}
    oncompositionend={() => { composing = false; queueMicrotask(commitInput) }}
    onpaste={paste}
  ></textarea>
  <p id={`terminal-help-${id}`} class="sr-only">Terminal conectado al shell. Escribe comandos y pulsa Enter. Las flechas, Tab y combinaciones Control se envían al proceso activo.</p>
  <pre class="sr-only" aria-label="Contenido del terminal">{screenText}</pre>
  {#if error}<p class="terminal-error" role="alert">{error}</p>{/if}
</div>

<style>
  .terminal-viewport { position: relative; width: 100%; height: 100%; min-width: 0; min-height: 0; overflow: hidden; }
  canvas { display: block; width: 100%; height: 100%; }
  textarea { position: absolute; width: 2px; height: 22px; padding: 0; border: 0; outline: 0; resize: none; opacity: 0.01; color: transparent; background: transparent; caret-color: transparent; overflow: hidden; }
  .terminal-error { position: absolute; left: 12px; right: 12px; bottom: 12px; padding: 10px 14px; border: 1px solid #ef444466; border-radius: 8px; background: #301b20; color: #fecaca; font: 13px/1.5 system-ui, sans-serif; overflow-wrap: anywhere; }
  .sr-only { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip: rect(0,0,0,0); white-space: nowrap; border: 0; }
</style>
