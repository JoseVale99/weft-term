<script lang="ts">
  import { t } from './i18n.svelte'
  import { onMount } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { KeyRound } from '@lucide/svelte'
  import Choice from './Choice.svelte'

  let { desktop }: { desktop: boolean } = $props()
  const providers = [
    { id: 'openai', name: 'OpenAI', endpoint: 'https://api.openai.com/v1' },
    { id: 'opencode', name: 'OpenCode Console', endpoint: 'https://opencode.ai/inference/openai/v1' },
    { id: 'openrouter', name: 'OpenRouter', endpoint: 'https://openrouter.ai/api/v1' },
    { id: 'groq', name: 'Groq', endpoint: 'https://api.groq.com/openai/v1' },
    { id: 'ollama', name: 'Ollama', endpoint: 'http://localhost:11434/v1' },
    { id: 'custom', name: 'Servidor compatible', endpoint: 'https://servidor.example/v1' },
  ]
  let provider = $state('openai')
  let model = $state('')
  let baseUrl = $state('')
  let key = $state('')
  let keyPresent = $state(false)
  let busy = $state(false)
  let ready = $state(false)
  let error = $state('')
  let status = $state('')
  let selected = $derived(providers.find(option => option.id === provider))
  // The save button enables only with edits against the last loaded/saved
  // connection, matching the settings-page button discipline.
  let baseline = $state('')
  const connectionJson = () => JSON.stringify({ provider, model, baseUrl, key })
  const connectionDirty = $derived(baseline !== '' && connectionJson() !== baseline)

  const providerOptions = $derived([
    ...(!selected ? [{ value: provider, label: provider }] : []),
    ...providers.map(option => ({ value: option.id, label: option.name })),
  ])

  async function load() {
    const info = await invoke<{ provider: string | null; model: string | null; base_url: string | null; key_present: boolean }>('agent_info')
    provider = info.provider ?? 'openai'
    model = info.model ?? ''
    baseUrl = info.base_url ?? ''
    keyPresent = info.key_present
    baseline = JSON.stringify({ provider, model, baseUrl, key: '' })
    ready = true
  }

  onMount(() => {
    if (desktop) void load().catch(reason => error = String(reason))
  })

  async function save(removeKey = false) {
    busy = true
    error = ''
    status = ''
    try {
      await invoke('agent_connection_save', {
        connection: { provider, model, base_url: baseUrl },
        key: removeKey ? null : key || null,
        removeKey,
      })
      key = ''
      await load()
      status = removeKey ? 'Clave de sesión eliminada.' : 'Conexión guardada.'
    } catch (reason) {
      error = String(reason)
    } finally {
      busy = false
    }
  }
</script>

<section class="mx-auto w-full max-w-4xl overflow-auto px-6 py-8 lg:px-12">
  <h1 class="text-3xl font-semibold tracking-tight">{t("Proveedor de IA")}</h1>
  <p class="mt-2 text-muted">{t("Elige el servicio y el modelo que usa el asistente.")}</p>
  <form class="settings-card mt-7" onsubmit={event => { event.preventDefault(); void save() }}>
    <fieldset disabled={!ready || busy} class="grid gap-5 disabled:opacity-60">
      <legend class="mb-4 flex items-center gap-2 font-semibold"><KeyRound size={17} aria-hidden="true" /> {t("Conexión")}</legend>
      <div class="grid gap-5 sm:grid-cols-2">
        <div class="grid gap-2">{t("Proveedor")}
          <Choice label={t("Proveedor")} value={provider} options={providerOptions}
            onchange={next => { provider = next; baseUrl = ''; model = ''; key = ''; keyPresent = false }} />
        </div>
        <label class="grid gap-2">{t("Identificador de modelo")}
          <input class="settings-input" bind:value={model} required spellcheck="false" />
        </label>
      </div>
      <label class="grid gap-2">{t("URL base de Chat Completions")}
        <input class="settings-input font-mono" type="url" bind:value={baseUrl} oninput={() => keyPresent = false} required={provider === 'custom'} placeholder={selected?.endpoint ?? ''} spellcheck="false" />
      </label>
      <label class="grid gap-2">{t("Clave API")}
        <input class="settings-input" type="password" bind:value={key} autocomplete="off" placeholder={keyPresent ? 'Clave disponible' : 'Introduce tu clave'} />
      </label>
      <p class="text-xs leading-relaxed text-muted">{t("La clave introducida aquí dura hasta cerrar Weft. Para conservarla entre sesiones, usa una variable de entorno del proveedor o WEFT_API_KEY.")}</p>
      <div class="flex flex-wrap items-center gap-3">
        <button class="weft-button weft-button--primary" disabled={!connectionDirty || busy}>{t("Guardar conexión")}</button>
        {#if keyPresent}<button type="button" class="weft-button weft-button--quiet" onclick={() => void save(true)}>{t("Quitar clave de sesión")}</button>{/if}
      </div>
    </fieldset>
    {#if !desktop}<p class="mt-4 text-muted">{t("Abre Weft en Tauri para guardar la conexión.")}</p>{/if}
    {#if error}<p class="mt-4 text-red-400" role="alert">{t(error)}</p>{/if}
    {#if status}<p class="mt-4 text-accent" role="status">{t(status)}</p>{/if}
  </form>
</section>
