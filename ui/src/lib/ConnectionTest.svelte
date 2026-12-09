<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'

  let { disabled = false }: { disabled?: boolean } = $props()
  let checking = $state(false)
  let status = $state('')
  let failed = $state(false)

  async function check() {
    if (checking || disabled) return
    checking = true
    status = ''
    failed = false
    try {
      status = await invoke<string>('agent_connection_test')
    } catch (reason) {
      failed = true
      status = String(reason)
    } finally {
      checking = false
    }
  }
</script>

<div class="flex flex-wrap items-center gap-3">
  <button type="button" class="workbench-tool" disabled={disabled || checking} onclick={check}>
    {checking ? 'Comprobando conexión…' : 'Probar conexión'}
  </button>
  {#if status}<p class={failed ? 'text-red-400' : 'text-accent'} role={failed ? 'alert' : 'status'}>{status}</p>{/if}
</div>
