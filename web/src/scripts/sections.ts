import { sectionHref, site, type Locale } from '../config/site.ts';

export function sectionFor(url: URL, locale: Locale) {
  return site.sections.find(({ id, visible }) =>
    visible && sectionHref(locale, id) === url.pathname)?.id;
}

export function scrolledSectionUrl(doc: Document, url: URL, locale: Locale, height: number, atBottom: boolean) {
  const current = sectionFor(url, locale);
  if (!current || url.hash) return;
  const marker = Math.max(height / 3, (doc.querySelector('header')?.getBoundingClientRect().height ?? 0) + 1);
  const active = site.sections.findLast(({ id, visible }) => {
    const section = visible && doc.getElementById(id);
    return section && (atBottom || section.getBoundingClientRect().top <= marker);
  });
  if (!active || active.id === current) return;
  const next = new URL(url);
  next.pathname = sectionHref(locale, active.id);
  return next;
}

export function setupSections() {
  const locale = () => document.documentElement.lang as Locale;
  const updateLanguageLink = () => {
    const link = document.querySelector<HTMLAnchorElement>('header a[hreflang]');
    const id = sectionFor(new URL(location.href), locale());
    if (link && id) link.href = sectionHref(link.hreflang as Locale, id);
  };

  function goToSection(url: URL, direct = false) {
    const id = sectionFor(url, locale());
    const target = id && document.getElementById(id);
    if (!target) return;
    updateLanguageLink();
    const header = document.querySelector('header')?.getBoundingClientRect().height ?? 0;
    const top = id === 'hero' ? 0 : window.scrollY + target.getBoundingClientRect().top - header;
    window.scrollTo({ top, behavior: direct ? 'instant' : 'auto' });
  }

  history.scrollRestoration = 'manual';
  const initial = new URL(location.href);
  const legacy = site.sections.find(({ id, visible }) => visible && initial.hash === '#' + id);
  if (legacy) {
    initial.pathname = sectionHref(locale(), legacy.id);
    initial.hash = '';
    history.replaceState(history.state, '', initial);
  }
  updateLanguageLink();
  if (!initial.hash && (legacy || sectionFor(initial, locale()) !== 'hero')) goToSection(initial, true);

  document.addEventListener('scrollend', () => {
    const atBottom = window.scrollY + window.innerHeight >= document.documentElement.scrollHeight - 1;
    const next = scrolledSectionUrl(document, new URL(location.href), locale(), window.innerHeight, atBottom);
    if (!next) return;
    history.replaceState(history.state, '', next);
    updateLanguageLink();
  });

  // Leave cross-language navigation to Astro. Section links keep the live DOM intact.
  document.addEventListener('click', event => {
    if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    const link = event.target instanceof Element && event.target.closest<HTMLAnchorElement>('a[href]');
    if (!link || link.target || link.hasAttribute('download')) return;
    const url = new URL(link.href);
    if (url.origin !== location.origin || url.hash || !sectionFor(url, locale())) return;
    event.preventDefault();
    if (url.href !== location.href) history.pushState({ ...history.state, scrollY: 0 }, '', url);
    goToSection(url);
  }, true);

  window.addEventListener('popstate', event => {
    const url = new URL(location.href);
    if (url.hash || !sectionFor(url, locale())) return;
    event.stopImmediatePropagation();
    requestAnimationFrame(() => goToSection(url, true));
  }, true);
  document.addEventListener('astro:after-swap', updateLanguageLink);
}
