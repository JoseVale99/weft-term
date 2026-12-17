export function setupGallery(root: HTMLElement, activePanel?: string) {
  const controls = root.querySelector<HTMLElement>('[data-controls]');
  if (!controls) return;
  const buttons = controls.querySelectorAll('button');
  const panels = root.querySelectorAll('figure');
  if (!buttons.length || buttons.length !== panels.length) return;

  function select(active: number) {
    buttons.forEach((button, index) => {
      button.setAttribute('aria-pressed', String(index === active));
      panels[index].hidden = index !== active;
    });
  }

  buttons.forEach((button, index) => button.addEventListener('click', () => select(index)));
  const index = Array.from(panels).findIndex(panel => panel.id === activePanel);
  select(Math.max(0, index));
  controls.hidden = false;
}
