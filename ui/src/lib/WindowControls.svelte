<script module lang="ts">
  export type WindowControl = 'minimize' | 'maximize' | 'close'
  export type WindowControlLayout = { left: WindowControl[]; right: WindowControl[] }
</script>

<script lang="ts">
  import { t } from './i18n.svelte'
  import { onMount } from 'svelte'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { Copy, Minus, Square, X } from '@lucide/svelte'

  let { controls, side, onError }: { controls: WindowControl[]; side: 'left' | 'right'; onError: (message: string) => void } = $props()
  const window = getCurrentWindow()
  let maximized = $state(false)
  const maximizeLabel = $derived(maximized ? 'Restaurar ventana' : 'Maximizar ventana')

  function run(action: Promise<void>) {
    void action.catch(reason => onError(String(reason)))
  }

  async function updateMaximized() {
    maximized = await window.isMaximized()
  }

  onMount(() => {
    const subscription = window.onResized(() => run(updateMaximized()))
    run(subscription.then(updateMaximized))
    return () => { void subscription.then(unlisten => unlisten()).catch(() => {}) }
  })
</script>

<div role="group" aria-label={t("Controles de ventana")} class={['flex shrink-0 items-center gap-0.5 border-content/10', side === 'left' ? 'mr-1 border-r pr-2' : 'ml-1 border-l pl-2']}>
  {#each controls as control (control)}
    {#if control === 'minimize'}
    <button type="button" class="weft-button weft-button--icon" aria-label={t("Minimizar ventana")} title={t("Minimizar ventana")}
      onclick={() => run(window.minimize())}><Minus size={15} aria-hidden="true" /></button>
    {:else if control === 'maximize'}
    <button type="button" class="weft-button weft-button--icon" aria-label={t(maximizeLabel)} title={t(maximizeLabel)}
      onclick={() => run(window.toggleMaximize().then(updateMaximized))}>
      {#if maximized}<Copy size={13} aria-hidden="true" />{:else}<Square size={13} aria-hidden="true" />{/if}
    </button>
    {:else}
    <button type="button" class="weft-button weft-button--icon enabled:hover:bg-red-700 enabled:hover:text-white"
      aria-label={t("Cerrar ventana")} title={t("Cerrar ventana")} onclick={() => run(window.close())}><X size={15} aria-hidden="true" /></button>
    {/if}
  {/each}
</div>

