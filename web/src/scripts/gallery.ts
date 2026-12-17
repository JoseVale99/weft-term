export function setupGallery(root: HTMLElement) {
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
  select(0);
  controls.hidden = false;
}
