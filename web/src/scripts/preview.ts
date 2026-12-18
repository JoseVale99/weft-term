export function setupPreview(doc: Document) {
  const dialog = doc.querySelector<HTMLDialogElement>('dialog[data-preview]');
  if (!dialog || typeof dialog.showModal !== 'function') return;
  const viewport = dialog.querySelector<HTMLElement>('[data-image]')!;
  const zoom = dialog.querySelector<HTMLButtonElement>('[data-zoom]')!;
  const links = Array.from(doc.querySelectorAll<HTMLAnchorElement>('a[data-preview-title]'));
  let slides: HTMLAnchorElement[] = [];
  let index = 0;

  function setZoom(active: boolean) {
    zoom.setAttribute('aria-pressed', String(active));
    viewport.toggleAttribute('data-zoomed', active);
    viewport.scrollTop = viewport.scrollLeft = 0;
  }

  const show = (position: number) => {
    index = (position + slides.length) % slides.length;
    const link = slides[index];
    const title = link.dataset.previewTitle ?? '';
    const image = doc.createElement('img');
    image.alt = link.querySelector('img')?.alt ?? title;
    image.onload = () => image.style.setProperty('--natural-width', image.naturalWidth + 'px');
    image.src = link.href;
    const overlay = link.querySelector<HTMLElement>("[data-fetch][data-platform]");
    if (overlay) {
      const frame = doc.createElement("div");
      frame.className = "fetch-preview";
      image.onload = () => {
        frame.style.setProperty("--ratio", String(image.naturalWidth / image.naturalHeight));
        frame.style.setProperty("--natural-width", image.naturalWidth + "px");
      };
      const layer = overlay.cloneNode(true) as HTMLElement;
      layer.classList.remove("playing");
      frame.append(image, layer);
      viewport.replaceChildren(frame);
    } else {
      viewport.replaceChildren(image);
    }
    setZoom(false);
    dialog.setAttribute('aria-label', title);
    dialog.querySelector('[data-title]')!.textContent = title;
    dialog.querySelector('[data-count]')!.textContent = (index + 1) + '/' + slides.length;
  };

  for (const link of links) {
    link.addEventListener('click', event => {
      if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey || event.button > 0) return;
      event.preventDefault();
      const candidates = links.filter(item => item.dataset.previewGroup === link.dataset.previewGroup);
      slides = candidates.filter((item, i) => candidates.findIndex(other => other.href === item.href) === i);
      const position = slides.findIndex(item => item.href === link.href);
      slides[position] = link;
      show(position);
      dialog.showModal();
    });
  }
  dialog.querySelector('[data-close]')!.addEventListener('click', () => dialog.close());
  dialog.querySelector('[data-next]')!.addEventListener('click', () => show(index + 1));
  dialog.querySelector('[data-previous]')!.addEventListener('click', () => show(index - 1));
  zoom.addEventListener('click', () => setZoom(!viewport.hasAttribute('data-zoomed')));
  dialog.addEventListener('click', event => {
    if (event.target === dialog) dialog.close();
  });
  dialog.addEventListener('keydown', event => {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    show(index + (event.key === 'ArrowLeft' ? -1 : 1));
  });
}
