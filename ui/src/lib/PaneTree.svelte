<script lang="ts">
  import { t } from './i18n.svelte'
  import type { Snippet } from 'svelte'
  import { splitRatio, type Layout } from './layout'
  import PaneTree from './PaneTree.svelte'

  let { layout, pane, update }: {
    layout: Layout
    pane: Snippet<[number]>
    update: (layout: Layout) => void
  } = $props()

  let area = $state<HTMLDivElement>()
  let dragging: number | null = null

  function setRatio(percent: number) {
    if ('Split' in layout) {
      update({ Split: { ...layout.Split, ratio: splitRatio(percent) } })
    }
  }

  function move(event: PointerEvent) {
    if (!area || dragging !== event.pointerId || 'Leaf' in layout) return
    const bounds = area.getBoundingClientRect()
    const stacked = layout.Split.orientation === 'Stacked'
    const size = stacked ? bounds.height : bounds.width
    const offset = stacked ? event.clientY - bounds.top : event.clientX - bounds.left
    if (size > 6) setRatio(100 * (offset - 3) / (size - 6))
  }

  function resizeKey(event: KeyboardEvent) {
    if ('Leaf' in layout) return
    const stacked = layout.Split.orientation === 'Stacked'
    const increase = event.key === (stacked ? 'ArrowDown' : 'ArrowRight')
    const decrease = event.key === (stacked ? 'ArrowUp' : 'ArrowLeft')
    if (!increase && !decrease) return
    event.preventDefault()
    setRatio(layout.Split.ratio + (increase ? 5 : -5))
  }
</script>

{#if 'Leaf' in layout}
  {#key layout.Leaf}
    {@render pane(layout.Leaf)}
  {/key}
{:else}
  {@const split = layout.Split}
  {@const stacked = split.orientation === 'Stacked'}
  {@const tracks = `minmax(0, ${split.ratio}fr) 6px minmax(0, ${100 - split.ratio}fr)`}
  <div bind:this={area} class="grid h-full min-h-0 w-full min-w-0"
    style:grid-template-rows={stacked ? tracks : 'minmax(0, 1fr)'}
    style:grid-template-columns={stacked ? 'minmax(0, 1fr)' : tracks}>
    <PaneTree layout={split.first} {pane} update={first => update({ Split: { ...split, first } })} />
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (The ARIA window splitter is keyboard-operable.) -->
    <div role="separator" tabindex="0" aria-label={t("Tamaño de los paneles")}
      aria-orientation={stacked ? 'horizontal' : 'vertical'}
      aria-valuemin={10} aria-valuemax={90} aria-valuenow={split.ratio}
      class={['touch-none bg-content/10 hover:bg-accent/50 focus-visible:bg-accent', stacked ? 'cursor-row-resize' : 'cursor-col-resize']}
      onpointerdown={event => {
        if (event.button !== 0) return
        event.preventDefault()
        event.currentTarget.focus({ preventScroll: true })
        dragging = event.pointerId
        event.currentTarget.setPointerCapture(event.pointerId)
      }}
      onpointermove={move}
      onlostpointercapture={() => dragging = null}
      onkeydown={resizeKey}>
    </div>
    <PaneTree layout={split.second} {pane} update={second => update({ Split: { ...split, second } })} />
  </div>
{/if}
