import assert from 'node:assert/strict';
import { readFile, stat } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { parseHTML } from 'linkedom';
import archive from "../src/data/releases.json" with { type: "json" };
import releaseData from '../src/data/release.json' with { type: 'json' };

const dist = fileURLToPath(new URL('../dist/', import.meta.url));
const routes = [
  { file: 'index.html', lang: 'es', path: '/' },
  { file: 'en/index.html', lang: 'en', path: '/en/' },
];

for (const route of routes) {
  test(`${route.path} has valid SEO, sections, links, images, and a small JS budget`, async () => {
    const html = await readFile(join(dist, route.file), 'utf8');
    const { document } = parseHTML(html);
    assert.equal(document.documentElement.lang, route.lang);
    assert.ok(document.querySelector('body > .weft-loader .weft-loader-spinner'));
    assert.equal(document.querySelectorAll('h1').length, 1);
    assert.equal(document.querySelector('link[rel="canonical"]')?.getAttribute('href'), `https://www.weft.qd.je${route.path}`);
    assert.equal(document.querySelector('link[hreflang="x-default"]')?.getAttribute('href'), 'https://www.weft.qd.je/');
    assert.equal(document.querySelector('link[hreflang="es"]')?.getAttribute('href'), 'https://www.weft.qd.je/');
    assert.equal(document.querySelector('link[hreflang="en"]')?.getAttribute('href'), 'https://www.weft.qd.je/en/');
    assert.equal(document.querySelector('meta[property="og:image"]')?.getAttribute('content'), 'https://www.weft.qd.je/og.png');
    assert.doesNotMatch(document.documentElement.textContent ?? '', /[\u2013\u2014]/u);
    for (const meta of document.querySelectorAll('meta[content]')) assert.doesNotMatch(meta.getAttribute('content') ?? '', /[\u2013\u2014]/u);

    const ids = Array.from(document.querySelectorAll('[id]'), (element) => element.id);
    assert.equal(new Set(ids).size, ids.length);
    for (const id of ['content', 'hero', 'features', 'screenshots', 'native', 'download', 'faq']) assert.ok(ids.includes(id), id);
    for (const anchor of document.querySelectorAll('a[href*="#"]')) {
      const href = anchor.getAttribute('href') ?? '';
      const [path, fragment] = href.split('#');
      if (!fragment || (path && path !== route.path)) continue;
      assert.ok(document.getElementById(fragment), href);
    }

    assert.ok(document.querySelector('#benchmark'));
    assert.match(document.querySelector('#benchmark')?.textContent ?? '', /14[.,]4 MiB/);
    assert.match(document.querySelector('#benchmark')?.textContent ?? '', /109[.,]9 MiB/);
    assert.match(document.querySelector('#benchmark')?.textContent ?? '', /86[.,]9%/);
    assert.ok(document.querySelector('#benchmark details code')?.textContent?.includes('three_full_histories'));
    assert.ok(document.querySelector('[data-workspace-demo] [data-workspace-split]'));
    assert.ok(document.querySelector('#contributors a[href="https://github.com/Krauser-alv"]'));
    assert.equal(document.querySelectorAll('#contributors .contributor-card').length, 2);
    assert.ok(document.querySelector('[data-os-group="windows"] a[href="https://apps.microsoft.com/detail/9NKB5VVPQQQ0"]'));
    assert.equal(document.querySelectorAll('[data-os-group]').length, 3);
    assert.equal(document.querySelectorAll('[data-package]').length, releaseData.packages.length);
    assert.equal(document.querySelectorAll('#faq details').length, 4);
    assert.equal(document.querySelectorAll('[data-os-picker] option').length, 4);
    for (const row of document.querySelectorAll('[data-package]')) {
      assert.ok(row.querySelector('a[href]'));
      assert.ok(row.querySelector('details:not([open]) > summary'));
      assert.equal(row.querySelector('code')?.textContent, row.querySelector('[data-copy]')?.getAttribute('data-copy'));
    }
    assert.equal(document.querySelector('[data-terminal-static]')?.hasAttribute('hidden'), false);
    const rows = Array.from(document.querySelectorAll("#versions [data-version]"));
    assert.ok(rows.length <= 4);
    assert.ok(rows.every(row => row.querySelector('a[href="#download"]')));
    assert.equal(archive[0].tag, releaseData.tag, "Run npm run sync:releases after updating release.json");
    assert.deepEqual(rows.map(row => row.getAttribute("data-version")), archive.slice(1).map(r => r.tag));
    for (const [i, row] of rows.entries()) {
      const { tag, files } = archive[i + 1];
      assert.ok(row.querySelector(`a[href="https://github.com/JoseVale99/weft-term/releases/tag/${tag}"]`));
      for (const file of files) assert.ok(row.querySelector(`a[href="https://github.com/JoseVale99/weft-term/releases/download/${tag}/${file}"]`));
    }
    for (const pkg of releaseData.packages) {
      const url = `https://github.com/JoseVale99/weft-term/releases/download/${releaseData.tag}/${pkg.file}`;
      assert.ok(document.querySelector(`a[href="${url}"]`), url);
      assert.ok(document.body.textContent?.includes(pkg.file), pkg.file);
    }

    for (const theme of ['light', 'dark']) {
      const selector = `[data-shot-theme="${theme}"]`;
      assert.ok(document.querySelector(`#hero ${selector} [data-fetch]`));
      assert.equal(document.querySelectorAll("#hero [data-system], #hero [data-replay], #hero details").length, 0);
      const hero = document.querySelector(`#hero ${selector} img`);
      assert.ok(hero);
      const links = document.querySelectorAll(`#screenshots a${selector}`);
      assert.equal(links.length, 7);
      const settings = document.querySelectorAll(`[data-slide] a${selector}`);
      assert.equal(new Set(Array.from(settings, link => link.getAttribute('href'))).size, 5);
      assert.equal(document.querySelectorAll('[data-dot]').length, settings.length);
      assert.equal(links[0].querySelector('img')?.getAttribute('src'), hero.getAttribute('src'));
      for (const link of links) {
        const isSpanish = route.lang === 'es';
        assert.equal(link.getAttribute('href')?.includes('/es-'), isSpanish);
        assert.equal(link.querySelector('img')?.getAttribute('src')?.includes('/es-'), isSpanish);
        for (const source of link.querySelectorAll('source')) {
          assert.equal(source.getAttribute('srcset')?.includes('/es-'), isSpanish);
        }
        assert.equal(link.getAttribute('href')?.includes('-paper.'), theme === 'light');
        assert.equal(link.querySelector('img')?.getAttribute('src')?.includes('-paper.'), theme === 'light');
      }
    }
    for (const image of document.querySelectorAll('img')) {
      assert.ok(image.getAttribute('alt'));
      assert.ok(Number(image.getAttribute('width')) > 0);
      assert.ok(Number(image.getAttribute('height')) > 0);
    }
    assert.ok(document.querySelectorAll('source[type="image/avif"]').length >= 3);
    assert.ok(document.querySelectorAll('source[type="image/webp"]').length >= 3);

    const scripts = [...new Set(Array.from(document.querySelectorAll('script[src]'), (script) => script.getAttribute('src') ?? ''))];
    let bytes = 0;
    for (const script of scripts) bytes += (await stat(join(dist, script))).size;
    assert.ok(bytes < 50 * 1024, `${bytes} bytes of JavaScript`);
  });
}

test('404, sitemap, robots, and cache headers are generated', async () => {
  const notFound = await readFile(join(dist, '404.html'), 'utf8');
  assert.match(notFound, /404/);
  assert.match(notFound, /noindex/);
  const sitemap = await readFile(join(dist, 'sitemap-0.xml'), 'utf8');
  assert.match(sitemap, /https:\/\/www\.weft\.qd\.je\//);
  assert.match(sitemap, /https:\/\/www\.weft\.qd\.je\/en\//);
  assert.doesNotMatch(sitemap, /404/);
  const robots = await readFile(join(dist, 'robots.txt'), 'utf8');
  assert.ok(robots.split(/\r?\n/).includes('Sitemap: https://www.weft.qd.je/sitemap-index.xml'));
  const headers = await readFile(join(dist, '_headers'), 'utf8');
  assert.match(headers, /max-age=31536000, immutable/);
  assert.doesNotMatch(headers, /X-Robots-Tag: noindex/);
});

for (const route of routes) {
  test(`${route.path} section links open the full landing page at clean URLs`, async () => {
    const { document } = parseHTML(await readFile(join(dist, route.file), 'utf8'));
    for (const id of ['features', 'screenshots', 'download']) {
      const path = route.path + id + '/';
      assert.ok(document.querySelector(`nav a[href="${path}"]`));
      if (id === 'download') assert.ok(document.querySelector(`#hero a[href="${path}"]`));
      const page = parseHTML(await readFile(join(dist, path, 'index.html'), 'utf8')).document;
      assert.equal(page.documentElement.lang, route.lang);
      assert.ok(page.getElementById(id));
      assert.ok(page.getElementById('hero'));
      assert.equal(page.querySelector('link[rel="canonical"]')?.getAttribute('href'), 'https://www.weft.qd.je' + route.path);
    }
  });
}
