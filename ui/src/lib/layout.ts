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

/** Replace one pane id everywhere in a layout, keeping the split shape. */
export function remapPane(layout: Layout, from: number, to: number): Layout {
  return 'Leaf' in layout
    ? { Leaf: layout.Leaf === from ? to : layout.Leaf }
    : { Split: { ...layout.Split, first: remapPane(layout.Split.first, from, to), second: remapPane(layout.Split.second, from, to) } }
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

export function sessionNumber<T extends { id: number }>(
  open: readonly T[], tab: T, label: (tab: T) => string,
): string {
  const name = label(tab)
  const matching = open.filter(other => label(other) === name)
  const index = matching.findIndex(other => other.id === tab.id)
  return matching.length > 1 && index >= 0 ? `#${index + 1}` : ''
}

export function projectPanelWidth(percent: number, editor: boolean): number {
  return Math.max(editor ? 33 : 15, Math.min(80, Math.round(percent)))
}
