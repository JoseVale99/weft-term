<script lang="ts">
  import { t } from './i18n.svelte'
  import { themes, ansiNames, createCustomTheme, customPreset, type CustomTheme, type ThemePreset } from './themes'

  let { initial, base, reserved, onApply, onCancel }: {
    initial: CustomTheme | undefined
    base: ThemePreset
    reserved: string[]
    onApply: (theme: CustomTheme) => void
    onCancel: () => void
  } = $props()

  let draft = $state<CustomTheme>(createCustomTheme('', themes[0]))
  const preview = $derived(customPreset(draft))
  const name = $derived(draft.name.trim())
  const duplicate = $derived(reserved.includes(name) && name !== initial?.name)

  function open(node: HTMLDialogElement) {
    draft = initial
      ? { ...createCustomTheme(initial.name, customPreset(initial)), special: { ...initial.special } }
      : createCustomTheme('', base)
    node.showModal()
  }

  function apply(event: SubmitEvent) {
    event.preventDefault()
    if (!name || duplicate) return
    onApply({ ...$state.snapshot(draft), name })
  }
</script>

<dialog use:open oncancel={onCancel} class="m-auto max-h-[90dvh] w-[min(36rem,95vw)] rounded-xl border border-content/20 bg-panel text-content backdrop:bg-black/50">
  <form class="grid gap-4 p-5" onsubmit={apply}>
    <h2 class="text-lg font-semibold">{initial ? t("Editar tema") : t("Crear tema")}</h2>
    <label class="grid gap-1">{t("Nombre")}
      <input class="settings-input" bind:value={draft.name} maxlength="64" required />
    </label>
    {#if duplicate}<p role="alert" class="text-red-400">{t("Ya existe un tema con ese nombre.")}</p>{/if}
    <div class="grid grid-cols-3 gap-3">
      <label class="grid gap-1">{t("Fondo")} <input type="color" bind:value={draft.terminal.background} /></label>
      <label class="grid gap-1">{t("Texto")} <input type="color" bind:value={draft.terminal.foreground} /></label>
      <label class="grid gap-1">{t("Acento")} <input type="color" bind:value={draft.terminal.cursor} /></label>
    </div>
    {#each [{ label: 'ANSI normal', group: draft.normal }, { label: 'ANSI brillante', group: draft.bright }] as row}
      <fieldset>
        <legend class="mb-1">{row.label}</legend>
        <div class="flex flex-wrap gap-1">
          {#each ansiNames as key, i}
            <input type="color" class="w-10" title={`${row.label} ${i + 1}`} aria-label={`${row.label} ${i + 1}`} bind:value={row.group[key]} />
          {/each}
        </div>
      </fieldset>
    {/each}
    <div aria-label={t("Vista previa del tema")} class="rounded-md p-3 font-mono text-xs" style:background={preview.surface} style:color={preview.text}>
      <span style:color={preview.accent}>~/weft</span> $ cargo test<br />
      <span style:color={preview.ansi[2]}>test result: ok</span>
      <div class="mt-3 grid grid-cols-8 gap-1" aria-hidden="true">
        {#each preview.ansi as color}<span class="h-3 rounded-sm" style:background={color}></span>{/each}
      </div>
    </div>
    <footer class="flex flex-wrap justify-end gap-2">
      <button type="button" class="weft-button" onclick={() => draft = { ...createCustomTheme(draft.name, base), special: { ...draft.special } }}>{t("Restablecer colores")}</button>
      <button type="button" class="weft-button" onclick={onCancel}>{t("Cancelar")}</button>
      <button class="weft-button weft-button--primary" disabled={!name || duplicate}>{t("Aplicar tema")}</button>
    </footer>
  </form>
</dialog>
