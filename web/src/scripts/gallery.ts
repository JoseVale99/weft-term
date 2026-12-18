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

export function setupCarousel(root: HTMLElement, initial = 0) {
  const controls = root.querySelector<HTMLElement>('[data-slide-controls]');
  const slides = root.querySelectorAll<HTMLElement>('[data-slide]');
  const dots = root.querySelectorAll<HTMLButtonElement>('[data-dot]');
  if (!controls || slides.length < 2 || slides.length !== dots.length) return;

  let current = 0;
  function show(index: number) {
    current = (index + slides.length) % slides.length;
    slides.forEach((slide, i) => {
      slide.hidden = i !== current;
      dots[i].setAttribute('aria-pressed', String(i === current));
    });
    root.dataset.current = String(current);
  }

  controls.querySelector('[data-back]')?.addEventListener('click', () => show(current - 1));
  controls.querySelector('[data-forward]')?.addEventListener('click', () => show(current + 1));
  dots.forEach((dot, i) => dot.addEventListener('click', () => show(i)));
  root.addEventListener('keydown', event => {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    show(current + (event.key === 'ArrowRight' ? 1 : -1));
    if ((event.target as HTMLElement).matches('[data-dot]')) dots[current].focus();
    else if ((event.target as HTMLElement).closest('[data-slide]')) {
      slides[current].querySelector<HTMLElement>(`[data-shot-theme="${root.ownerDocument.documentElement.dataset.theme}"]`)?.focus();
    }
  });

  let start: Touch | undefined;
  root.addEventListener('touchstart', event => {
    start = event.touches.length === 1 ? event.touches[0] : undefined;
  }, { passive: true });
  root.addEventListener('touchend', event => {
    if (!start) return;
    const end = event.changedTouches[0];
    const dx = end.clientX - start.clientX;
    const dy = end.clientY - start.clientY;
    start = undefined;
    if (Math.abs(dx) > Math.max(48, Math.abs(dy) * 1.5)) show(current + (dx < 0 ? 1 : -1));
  });
  show(initial);
  controls.hidden = false;
}
