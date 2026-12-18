import { setupCarousel, setupGallery } from './gallery.ts';
import { setupDownloads } from './download.ts';

export function captureView(doc: Document) {
  const header = doc.querySelector('header')?.getBoundingClientRect().bottom ?? 0;
  const section = Array.from(doc.querySelectorAll('main > section'))
    .find(element => element.getBoundingClientRect().bottom > header);
  return {
    section: section?.id,
    top: section?.getBoundingClientRect().top ?? 0,
    selectedOS: doc.querySelector<HTMLSelectElement>('[data-os-picker] select')?.value,
    slide: Number(doc.querySelector<HTMLElement>("[data-carousel]")?.dataset.current ?? 0),
    panel: doc.querySelector('[data-gallery] figure:not([hidden])')?.id,
    expanded: Array.from(doc.querySelectorAll('details'), item => item.open),
  };
}

export function restoreView(doc: Document, view?: ReturnType<typeof captureView>) {
  doc.querySelectorAll<HTMLElement>('[data-downloads]').forEach(root =>
    setupDownloads(root, { selectedOS: view?.selectedOS }));
  doc.querySelectorAll<HTMLElement>('[data-gallery]').forEach(root =>
    setupGallery(root, view?.panel));
  doc.querySelectorAll<HTMLElement>("[data-carousel]").forEach(root => setupCarousel(root, view?.slide));
  if (view) {
    doc.querySelectorAll('details').forEach((item, index) => {
      item.open = view.expanded[index] ?? false;
    });
  }
}
