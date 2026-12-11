<script lang="ts">
  import { tick } from 'svelte'
  import { Check, ChevronDown } from '@lucide/svelte'

  let {
    value,
    options,
    label,
    mono = false,
    onchange,
  }: {
    value: string
    options: { value: string; label: string }[]
    label: string
    mono?: boolean
    onchange: (value: string) => void
  } = $props()

  let open = $state(false)
  let active = $state(0)
  let root = $state<HTMLDivElement>()
  let menu = $state<HTMLUListElement>()

  const selected = $derived(options.find(option => option.value === value) ?? options[0])

  function pick(next: string) {
    open = false
    if (next !== value) onchange(next)
  }

  function toggle() {
    open = !open
    if (open) active = Math.max(0, options.findIndex(option => option.value === value))
  }

  function move(step: number) {
    active = Math.min(options.length - 1, Math.max(0, active + step))
    void tick().then(() => menu?.querySelector('[data-active="true"]')?.scrollIntoView({ block: 'nearest' }))
  }

  function onkeydown(event: KeyboardEvent) {
    if (!open) {
      if (['Enter', ' ', 'ArrowDown', 'ArrowUp'].includes(event.key)) {
        event.preventDefault()
        toggle()
      }
      return
    }
    if (event.key === 'Escape') open = false
    else if (event.key === 'ArrowDown') { event.preventDefault(); move(1) }
    else if (event.key === 'ArrowUp') { event.preventDefault(); move(-1) }
    else if (event.key === 'Home') { event.preventDefault(); active = 0 }
    else if (event.key === 'End') { event.preventDefault(); active = options.length - 1 }
    else if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); pick(options[active].value) }
    else if (event.key === 'Tab') open = false
  }

  function onoutside(event: PointerEvent) {
    if (open && root && event.target instanceof Node && !root.contains(event.target)) open = false
  }

  $effect(() => {
    document.addEventListener('pointerdown', onoutside)
    return () => document.removeEventListener('pointerdown', onoutside)
  })
</script>

<div bind:this={root} class="relative">
  <button
    type="button"
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-label={label}
    class="flex min-h-8 w-full items-center justify-between gap-2 rounded-lg border border-content/20 bg-surface/75 px-3 py-1.5 text-sm transition-colors hover:border-content/40"
    class:border-accent={open}
    onclick={toggle}
    {onkeydown}
  >
    <span class={mono ? 'font-mono' : undefined}>{selected?.label}</span>
    <span class="shrink-0 text-muted transition-transform" class:rotate-180={open}><ChevronDown size={14} aria-hidden="true" /></span>
  </button>
  {#if open}
    <ul
      bind:this={menu}
      role="listbox"
      aria-label={label}
      class="absolute right-0 z-40 mt-1 max-h-60 min-w-full overflow-auto rounded-lg border border-content/15 bg-panel p-1 shadow-xl shadow-black/30"
    >
      {#each options as option, index (option.value)}
        <li
          role="option"
          aria-selected={option.value === value}
          data-active={index === active}
          tabindex="-1"
          class={['flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-1.5 text-sm whitespace-nowrap',
            option.value === value ? 'text-accent' : index === active ? 'bg-content/10 text-content' : 'text-muted']}
          onpointermove={() => active = index}
          onkeydown={event => { if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); pick(option.value) } }}
          onclick={() => pick(option.value)}
        >
          <span class="flex w-3.5 shrink-0">{#if option.value === value}<Check size={13} aria-hidden="true" />{/if}</span>
          <span class={mono ? 'font-mono' : undefined}>{option.label}</span>
        </li>
      {/each}
    </ul>
  {/if}
</div>
