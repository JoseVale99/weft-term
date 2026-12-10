<script lang="ts">
  import { onMount } from 'svelte'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { Copy, Minus, Square, X } from '@lucide/svelte'

  let { onError }: { onError: (message: string) => void } = $props()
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

<div role="group" aria-label="Controles de ventana" class="ml-1 flex shrink-0 items-center gap-0.5 border-l border-content/10 pl-2">
  <button type="button" class="weft-button weft-button--icon" aria-label="Minimizar ventana" title="Minimizar ventana"
    onclick={() => run(window.minimize())}><Minus size={15} aria-hidden="true" /></button>
  <button type="button" class="weft-button weft-button--icon" aria-label={maximizeLabel} title={maximizeLabel}
    onclick={() => run(window.toggleMaximize().then(updateMaximized))}>
    {#if maximized}<Copy size={13} aria-hidden="true" />{:else}<Square size={13} aria-hidden="true" />{/if}
  </button>
  <button type="button" class="weft-button weft-button--icon enabled:hover:bg-red-700 enabled:hover:text-white"
    aria-label="Cerrar ventana" title="Cerrar ventana" onclick={() => run(window.close())}><X size={15} aria-hidden="true" /></button>
</div>

