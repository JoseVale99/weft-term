// Snapshot merges retain row references. Include a margin for glyph overhang.
export function repaintBand(previous: readonly unknown[], next: readonly unknown[]) {
  if (previous.length !== next.length) return { start: 0, end: next.length }
  const first = next.findIndex((line, index) => line !== previous[index])
  if (first < 0) return null
  const last = next.findLastIndex((line, index) => line !== previous[index])
  return { start: Math.max(0, first - 1), end: Math.min(next.length, last + 2) }
}

// Keep exit, title and directory notifications alive while minimized.
export function terminalPollDelay(hidden: boolean, wake: boolean, delay: number) {
  if (wake) return 0
  return hidden ? Math.max(500, delay) : delay
}
