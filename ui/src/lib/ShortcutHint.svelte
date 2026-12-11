<script lang="ts">
  import { shortcutHint, type Shortcut, type ShortcutBindings } from './appearance'

  let { action, bindings }: { action: Shortcut; bindings: ShortcutBindings } = $props()
</script>

<kbd class="weft-kbd" aria-hidden="true">{shortcutHint(action, bindings)}</kbd>
