export type Orientation = 'SideBySide' | 'Stacked'
export type Layout = { Leaf: number } | { Split: {
  orientation: Orientation
  ratio: number
  first: Layout
  second: Layout
} }

export function panes(layout: Layout): number[] {
  return 'Leaf' in layout ? [layout.Leaf] : [...panes(layout.Split.first), ...panes(layout.Split.second)]
}

export function moveWithinGroup<T extends { id: number; pinned: boolean }>(
  ordered: T[], source: number, target: number,
): T[] {
  const from = ordered.findIndex(tab => tab.id === source)
  const to = ordered.findIndex(tab => tab.id === target)
  if (from < 0 || to < 0 || from === to || ordered[from].pinned !== ordered[to].pinned) return ordered
  const moved = [...ordered]
  moved.splice(to, 0, ...moved.splice(from, 1))
  return moved
}

export function splitRatio(position: number): number {
  return Math.min(90, Math.max(10, Math.round(position)))
}
