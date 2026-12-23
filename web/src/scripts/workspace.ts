export function setupWorkspaceDemo(doc: Document) {
  for (const root of doc.querySelectorAll<HTMLElement>('[data-workspace-demo]')) {
    const controls = root.querySelector<HTMLElement>('[data-workspace-controls]');
    const tabs = [...root.querySelectorAll<HTMLButtonElement>('[data-workspace-tab]')];
    const views = [...root.querySelectorAll<HTMLElement>('[data-workspace-view]')];
    const split = root.querySelector<HTMLButtonElement>('[data-workspace-split]');
    const pane = root.querySelector<HTMLElement>('[data-workspace-pane]');
    const layout = root.querySelector<HTMLElement>('[data-workspace-layout]');
    const run = root.querySelector<HTMLButtonElement>('[data-workspace-run]');
    const output = root.querySelector<HTMLElement>('[data-workspace-result]');
    if (!controls || !split || !pane || !layout || !run || !output) continue;
    controls.hidden = false;
    split.hidden = false;
    for (const tab of tabs) tab.onclick = () => {
      for (const candidate of tabs) candidate.setAttribute('aria-pressed', String(candidate === tab));
      for (const view of views) view.hidden = view.dataset.workspaceView !== tab.dataset.workspaceTab;
    };
    split.onclick = () => {
      const active = split.getAttribute('aria-pressed') !== 'true';
      split.setAttribute('aria-pressed', String(active));
      pane.hidden = !active;
      layout.dataset.demoSplit = String(active);
    };
    run.onclick = () => { output.hidden = false; };
  }
}
