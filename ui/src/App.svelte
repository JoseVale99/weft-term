<script lang="ts">
  let view = $state<'terminal' | 'appearance'>('terminal')
  let light = $state(false)
  let fontSize = $state(15)
</script>

<div class="flex h-screen min-h-96 overflow-hidden font-sans text-sm" class:bg-zinc-100={light} class:text-zinc-900={light} class:bg-zinc-950={!light} class:text-zinc-200={!light}>
  <aside class="flex w-60 shrink-0 flex-col border-r border-zinc-500/20 p-4">
    <div class="mb-9 flex items-center gap-3 px-2"><span class="flex size-8 items-center justify-center rounded-lg bg-teal-500/15 font-semibold text-teal-500">w</span><span class="text-base font-semibold tracking-tight">weft</span></div>
    <nav aria-label="Principal" class="space-y-1">
      <button class={["w-full rounded-lg px-3 py-2.5 text-left hover:bg-zinc-500/10 focus-visible:outline-2 focus-visible:outline-teal-500", { "bg-zinc-500/15": view === "terminal" }]} onclick={() => view = 'terminal'}>Terminal</button>
      <button class={["w-full rounded-lg px-3 py-2.5 text-left hover:bg-zinc-500/10 focus-visible:outline-2 focus-visible:outline-teal-500", { "bg-zinc-500/15": view === "appearance" }]} onclick={() => view = 'appearance'}>Apariencia</button>
    </nav>
    <p class="mt-auto px-3 text-xs text-zinc-500">Weft Desktop · Desarrollo</p>
  </aside>
  <main class="flex min-w-0 flex-1 flex-col">
    <header class="flex h-16 shrink-0 items-center border-b border-zinc-500/20 px-8 font-medium">{view === 'terminal' ? 'Terminal' : 'Apariencia'}</header>
    {#if view === 'appearance'}
      <section class="mx-auto w-full max-w-3xl space-y-8 p-8">
        <div><h1 class="text-2xl font-semibold tracking-tight">Tu espacio de trabajo</h1><p class="mt-2 text-zinc-500">Vista previa de apariencia del nuevo escritorio.</p></div>
        <div class="flex items-center justify-between border-b border-zinc-500/20 pb-6"><label for="light">Tema claro</label><input id="light" type="checkbox" bind:checked={light} class="size-5 accent-teal-500" /></div>
        <div class="flex items-center justify-between"><label for="font">Tamaño del terminal</label><div class="flex items-center gap-4"><input id="font" type="range" min="8" max="48" bind:value={fontSize} class="accent-teal-500" /><output for="font" class="w-12 tabular-nums">{fontSize} px</output></div></div>
        <div class="rounded-xl border border-zinc-500/20 p-6 font-mono leading-relaxed" style:font-size={`${fontSize}px`}><span class="text-teal-500">~/projects</span><span class="text-zinc-500"> $ </span>cargo test<br /><span class="text-zinc-500">Vista previa tipográfica</span></div>
        <p class="text-xs text-zinc-500">Esta vista previa es local. La conexión y el guardado mediante Rust se incorporan con el host Tauri.</p>
      </section>
    {:else}
      <section class="flex flex-1 items-center justify-center p-8"><div class="max-w-md"><h1 class="text-xl font-semibold">Preparando el nuevo escritorio</h1><p class="mt-3 leading-relaxed text-zinc-500">La interfaz Svelte y Tailwind ya está inicializada. El siguiente hito conecta este escritorio con las sesiones PTY del motor Rust mediante Tauri.</p><button class="mt-6 rounded-lg border border-zinc-500/30 px-4 py-2 hover:bg-zinc-500/10" onclick={() => view = 'appearance'}>Ver apariencia</button></div></section>
    {/if}
  </main>
</div>
