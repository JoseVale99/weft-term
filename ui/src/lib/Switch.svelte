<script lang="ts">
  let {
    checked = false,
    label,
    disabled = false,
    id,
    onchange,
  }: {
    checked?: boolean
    label: string
    disabled?: boolean
    id?: string
    onchange: (value: boolean) => void
  } = $props()
</script>

<button
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  {id}
  {disabled}
  class={[
    'relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors duration-150',
    checked
      ? 'border-accent bg-accent'
      : 'border-content/25 bg-content/10',
    disabled ? 'cursor-not-allowed opacity-40' : 'cursor-pointer',
  ]}
  onclick={() => !disabled && onchange(!checked)}
>
  <span
    class={[
      'absolute h-3.5 w-3.5 rounded-full shadow transition-transform duration-150',
      checked ? 'translate-x-[1.15rem] bg-accent-contrast' : 'translate-x-0.75 bg-content/70',
    ]}
    style:background={checked ? 'var(--weft-surface)' : undefined}
  ></span>
</button>
