import assert from 'node:assert/strict';
import test from 'node:test';
import { parseHTML } from 'linkedom';
import { publicContributors, fetchContributors, setupContributors } from '../src/scripts/contributors.ts';
import { setupWorkspaceDemo } from '../src/scripts/workspace.ts';
import { scrolledSectionUrl } from '../src/scripts/sections.ts';
import { detectOperatingSystem, setupDownloads } from '../src/scripts/download.ts';
import { setupFastfetch } from '../src/scripts/fastfetch.ts';
import { animateTerminal } from '../src/scripts/terminal.ts';

function must<T extends Element = HTMLElement>(root: ParentNode, selector: string): T {
  const result = root.querySelector(selector);
  assert.ok(result);
  return result as T;
}

function terminal(document: Document): HTMLElement {
  document.body.innerHTML = `
    <div data-terminal>
      <div data-terminal-static>
        <div data-demo-step><span data-demo-command>weft</span><div data-demo-output>Ready</div></div>
        <div data-demo-step><span data-demo-command>cargo test</span><div data-demo-output>ok</div></div>
      </div>
      <div data-terminal-live hidden></div>
    </div>`;
  return document.querySelector('[data-terminal]') as unknown as HTMLElement;
}

test('terminal types once under five seconds and restores the full static example', async () => {
  const { document } = parseHTML('<html><body></body></html>');
  const root = terminal(document);
  let elapsed = 0;
  await animateTerminal(root, { wait: async (milliseconds) => { elapsed += milliseconds; } });
  assert.ok(elapsed > 0);
  assert.ok(elapsed < 5000);
  assert.equal(must(root, '[data-terminal-static]').hidden, false);
  assert.equal(must(root, '[data-terminal-live]').hidden, true);
  assert.equal(root.dataset.running, undefined);
});

test('reduced motion leaves the terminal static', async () => {
  const { document } = parseHTML('<html><body></body></html>');
  const root = terminal(document);
  let waited = false;
  await animateTerminal(root, { reducedMotion: true, wait: async () => { waited = true; } });
  assert.equal(waited, false);
  assert.equal(must(root, '[data-terminal-static]').hidden, false);
});

test('two terminal instances do not share state', async () => {
  const { document } = parseHTML('<html><body></body></html>');
  const first = terminal(document);
  first.id = 'first';
  const second = first.cloneNode(true) as HTMLElement;
  second.id = 'second';
  document.body.append(second);
  const animation = animateTerminal(first, { wait: async () => { await Promise.resolve(); } });
  assert.equal(must(first, '[data-terminal-static]').hidden, true);
  assert.equal(must(second, '[data-terminal-static]').hidden, false);
  await Promise.all([animation, animateTerminal(second, { reducedMotion: true })]);
  assert.equal(must(first, '[data-terminal-static]').hidden, false);
  assert.equal(must(second, '[data-terminal-static]').hidden, false);
});

function downloads() {
  const { document, window } = parseHTML(`
    <html><body><div data-downloads data-suggested-text="Suggested {os}" data-copied-text="Copied" data-copy-error-text="Failed">
      <label data-os-picker hidden><select>
        <option value="">All</option><option value="linux">Linux</option><option value="macos">macOS</option>
      </select></label>
      <p data-os-status></p>
      <section data-os-group="linux"><h3>Linux</h3><span data-suggested-badge hidden></span></section>
      <section data-os-group="macos"><h3>macOS</h3><span data-suggested-badge hidden></span></section>
      <article data-package><button data-copy="first command"></button><p data-copy-status></p></article>
      <article data-package><button data-copy="second command"></button><p data-copy-status></p></article>
    </div></body></html>`);
  return { document, window, root: document.querySelector('[data-downloads]') as unknown as HTMLElement };
}

test('OS detection suggests only a desktop system', () => {
  assert.equal(detectOperatingSystem('X11; Linux x86_64'), 'linux');
  assert.equal(detectOperatingSystem('Windows NT 10.0; Win64; x64'), 'windows');
  assert.equal(detectOperatingSystem('Macintosh; Intel Mac OS X 10_15_7'), 'macos');
  assert.equal(detectOperatingSystem('Linux; Android 15; Mobile'), null);
  assert.equal(detectOperatingSystem('iPhone; CPU iPhone OS 18_0 like Mac OS X'), null);
});

test('OS suggestion is local to the matching group', () => {
  const { root } = downloads();
  setupDownloads(root, { userAgent: 'X11; Linux x86_64', clipboard: { writeText: async () => {} } });
  assert.equal(must(root, '[data-os-group="linux"]').dataset.suggested, 'true');
  assert.equal(must(root, '[data-os-group="macos"]').dataset.suggested, undefined);
  assert.equal(must(root, '[data-os-group="linux"] [data-suggested-badge]').hidden, false);
  assert.equal(must(root, '[data-os-status]').textContent, 'Suggested Linux');
});

test('copy success and failure stay in their own package', async () => {
  const { root, window } = downloads();
  const written: string[] = [];
  setupDownloads(root, {
    userAgent: 'Android Mobile',
    clipboard: { writeText: async (text) => { written.push(text); if (text === 'second command') throw new Error('Denied'); } },
  });
  const buttons = root.querySelectorAll('button');
  buttons[0].dispatchEvent(new window.Event('click'));
  await Promise.resolve();
  await Promise.resolve();
  const statuses = root.querySelectorAll<HTMLElement>('[data-copy-status]');
  assert.deepEqual(written, ['first command']);
  assert.equal(statuses[0].textContent, 'Copied');
  assert.equal(statuses[1].textContent, '');

  buttons[1].dispatchEvent(new window.Event('click'));
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(statuses[0].textContent, 'Copied');
  assert.equal(statuses[1].textContent, 'Failed');
  assert.equal(statuses[1].dataset.state, 'error');
});

test('gallery keeps all screenshots accessible until enhanced and switches the visible view', async () => {
  const { setupGallery } = await import('../src/scripts/gallery.ts');
  const { document } = parseHTML('<main><div data-controls hidden><button></button><button></button></div><figure></figure><figure></figure></main>');
  const root = document.querySelector('main')!;
  const panels = root.querySelectorAll('figure');
  assert.equal(panels[1].hidden, false);
  setupGallery(root);
  assert.equal(root.querySelector('div')!.hidden, false);
  assert.equal(panels[1].hidden, true);
  const buttons = root.querySelectorAll('button');
  buttons[1].click();
  assert.equal(buttons[0].getAttribute('aria-pressed'), 'false');
  assert.equal(buttons[1].getAttribute('aria-pressed'), 'true');
  assert.equal(panels[0].hidden, true);
  assert.equal(panels[1].hidden, false);
});

test('download picker defaults to the detected OS and allows manual overrides', () => {
  const { root, window } = downloads();
  setupDownloads(root, { userAgent: 'Linux' });
  const select = must<HTMLSelectElement>(root, 'select');
  assert.equal(must(root, '[data-os-picker]').hidden, false);
  assert.equal(select.value, 'linux');
  const visible = () => Array.from(root.querySelectorAll<HTMLElement>('[data-os-group]'))
    .filter(group => !group.hidden).map(group => group.dataset.osGroup);
  assert.deepEqual(visible(), ['linux']);
  select.options[2].selected = true;
  select.dispatchEvent(new window.Event('change'));
  assert.deepEqual(visible(), ['macos']);
  select.options[0].selected = true;
  select.dispatchEvent(new window.Event('change'));
  assert.deepEqual(visible(), ['linux', 'macos']);
});

test('unsupported systems keep all desktop downloads available', () => {
  for (const userAgent of ['Android', 'X11; CrOS', 'Unknown']) {
    const { root } = downloads();
    setupDownloads(root, { userAgent });
    assert.equal(root.querySelectorAll('[data-os-group][hidden]').length, 0);
    assert.equal(must(root, '[data-os-picker]').hidden, false);
  }
});

test('switching language restores the selected OS, screenshot and expanded content', async () => {
  const { captureView, restoreView } = await import('../src/scripts/locale.ts');
  function page() {
    const { document } = downloads();
    document.body.insertAdjacentHTML('beforeend', `
      <div data-gallery><div data-controls><button></button><button></button></div>
      <figure id="terminal"></figure><figure id="project"></figure></div><details></details>`);
    return document;
  }
  const source = page();
  restoreView(source);
  must<HTMLOptionElement>(source, 'option[value="macos"]').selected = true;
  must(source, '[data-controls] button:last-child').click();
  must<HTMLDetailsElement>(source, 'details').open = true;
  const translated = page();
  restoreView(translated, captureView(source));
  assert.equal(must<HTMLSelectElement>(translated, 'select').value, 'macos');
  assert.equal(must(translated, '[data-os-group="linux"]').hidden, true);
  assert.equal(must(translated, '#project').hidden, false);
  assert.equal(must<HTMLDetailsElement>(translated, 'details').open, true);
  must(translated, '[data-controls] button').click();
  assert.equal(must(translated, '#project').hidden, true);
});

test('theme toggle reflects the initial palette and works without storage', async () => {
  const { setupTheme } = await import('../src/scripts/theme.ts');
  const { document } = parseHTML('<html data-theme="light"><body><button data-theme-toggle hidden></button></body></html>');
  const toggle = must(document, 'button');
  const saved: string[] = [];
  setupTheme(document, theme => { saved.push(theme); });
  assert.equal(toggle.hidden, false);
  assert.equal(toggle.getAttribute('aria-pressed'), 'true');
  toggle.click();
  assert.equal(document.documentElement.dataset.theme, 'dark');
  assert.deepEqual(saved, ['dark']);
  setupTheme(document, () => { throw new Error('Blocked'); });
  assert.equal(toggle.getAttribute('aria-pressed'), 'false');
  toggle.click();
  assert.equal(document.documentElement.dataset.theme, 'light');
  assert.equal(toggle.getAttribute('aria-pressed'), 'true');
});

test('image preview groups by theme, skips duplicate shots and resets zoom on navigation', async () => {
  const { setupPreview } = await import('../src/scripts/preview.ts');
  const { document, window } = parseHTML(`
    <a href="/a.png" data-preview-group="light" data-preview-title="A"><img alt="Terminal"><span data-fetch data-platform="windows" class="playing"></span></a>
    <a href="/b.png" data-preview-group="dark" data-preview-title="B"></a>
    <a href="/a.png" data-preview-group="light" data-preview-title="A"></a>
    <a href="/c.png" data-preview-group="light" data-preview-title="C"></a>
    <dialog data-preview><h2 data-title></h2><span data-count></span><div data-image></div>
      <button data-close></button><button data-next></button><button data-previous></button><button data-zoom></button>
    </dialog>`);
  const dialog = must<HTMLDialogElement>(document, 'dialog');
  dialog.showModal = () => { dialog.open = true; };
  dialog.close = () => { dialog.open = false; };
  setupPreview(document);
  must(document, 'a').click();
  assert.equal(dialog.open, true);
  assert.equal(must(dialog, '[data-count]').textContent, '1/2');
  assert.equal(must(dialog, 'img').getAttribute('alt'), 'Terminal');
  assert.ok(must(dialog, "[data-platform=windows]"));
  assert.equal(dialog.querySelector(".playing"), null);
  must(dialog, '[data-zoom]').click();
  assert.ok(must(dialog, '[data-image]').hasAttribute('data-zoomed'));
  must(dialog, '[data-next]').click();
  assert.equal(must(dialog, 'img').getAttribute('src'), '/c.png');
  assert.equal(must(dialog, '[data-zoom]').getAttribute('aria-pressed'), 'false');
  dialog.dispatchEvent(Object.assign(new window.Event('keydown'), { key: 'ArrowRight' }));
  assert.equal(must(dialog, '[data-title]').textContent, 'A');
  must(dialog, '[data-previous]').click();
  assert.equal(must(dialog, '[data-title]').textContent, 'C');
  must(dialog, '[data-close]').click();
  assert.equal(dialog.open, false);
  must(document, "a:nth-of-type(3)").click();
  assert.equal(dialog.querySelector("[data-platform]"), null);
});

test('appearance carousel wraps, handles swipes and restores the slide across languages', async () => {
  const { captureView, restoreView } = await import('../src/scripts/locale.ts');
  const page = () => parseHTML(`<html><body><div data-carousel>
    <div data-slide></div><div data-slide></div><div data-slide></div>
    <div data-slide-controls hidden><button data-back></button>
      <button data-dot></button><button data-dot></button><button data-dot></button>
      <button data-forward></button>
    </div></div></body></html>`);
  const { document, window } = page();
  restoreView(document);
  const root = must(document, '[data-carousel]');
  const active = () => Array.from(root.querySelectorAll('[data-slide]')).map(slide => slide.hasAttribute('hidden'));
  assert.deepEqual(active(), [false, true, true]);
  must(root, '[data-back]').click();
  assert.deepEqual(active(), [true, true, false]);
  must(root, '[data-forward]').click();
  assert.deepEqual(active(), [false, true, true]);
  root.dispatchEvent(Object.assign(new window.Event('touchstart'), { touches: [{ clientX: 150, clientY: 20 }] }));
  root.dispatchEvent(Object.assign(new window.Event('touchend'), { changedTouches: [{ clientX: 40, clientY: 30 }] }));
  assert.deepEqual(active(), [true, false, true]);
  const translated = page().document;
  restoreView(translated, captureView(document));
  assert.equal(must(translated, '[data-carousel]').dataset.current, '1');
  root.dispatchEvent(Object.assign(new window.Event('keydown'), { key: 'ArrowRight' }));
  assert.deepEqual(active(), [true, true, false]);
  must(root, '[data-dot]').click();
  assert.deepEqual(active(), [false, true, true]);
});

test('repository badge displays valid GitHub counts and falls back to a plain link', async () => {
  const { showStars } = await import('../src/scripts/stars.ts');
  for (const count of [0, 2, -1, null, 'invalid']) {
    const { document } = parseHTML('<a href="https://github.com/example/demo" data-star-label="GitHub stars: {count}">GitHub<span data-stars hidden><span></span></span></a>');
    const link = must<HTMLAnchorElement>(document, 'a');
    let endpoint = '';
    await showStars(link, async url => {
      endpoint = String(url);
      return Response.json({ stargazers_count: count });
    });
    assert.equal(endpoint, 'https://api.github.com/repos/example/demo');
    const valid = count === 0 || count === 2;
    assert.equal(must(link, '[data-stars]').hidden, !valid);
    assert.equal(link.getAttribute('aria-label'), valid ? 'GitHub stars: ' + count : null);
    assert.equal(link.textContent, valid ? 'GitHub' + count : 'GitHub');
  }
});


test('hero keeps the Fedora shot unless a matching desktop overlay is available', () => {
  for (const [agent, expected] of [['Windows NT', 'Windows'], ['Macintosh', 'macOS'], ['Linux', null], ['Android Linux', null], ['iPhone Mac OS X', null]] as const) {
    const { document } = parseHTML(`<main><img alt="Fedora"><div data-fetch>
      <pre hidden data-logo="windows"></pre><pre hidden data-logo="macos"></pre>
      <span data-os></span><span data-screen></span><span data-threads></span></div></main>`);
    const root = must(document, 'main');
    setupFastfetch(root, { userAgent: agent, width: 1440, height: 900, threads: 12 });
    assert.equal(root.querySelectorAll('pre:not([hidden])').length, expected ? 1 : 0);
    assert.equal(must(root, 'img').getAttribute('alt'), expected ? 'Fastfetch · ' + expected + ' · Weft' : 'Fedora');
    if (expected) {
      assert.equal(must(root, '[data-os]').textContent, expected);
      assert.equal(must(root, '[data-screen]').textContent, '1440 × 900');
      assert.equal(must(root, '[data-threads]').textContent, '12');
    }
  }
});


test('scrolling preserves language and query and only changes the route once per section', () => {
  const { document } = parseHTML('<html><body><section id="hero"></section><section id="features"></section><section id="faq"></section></body></html>');
  for (const [index, section] of [...document.querySelectorAll('section')].entries()) {
    section.getBoundingClientRect = () => ({ top: index * 800 - 750 } as DOMRect);
  }
  const url = new URL('https://example.org/en/?ref=test');
  const next = scrolledSectionUrl(document, url, 'en', 600, false);
  assert.equal(next?.href, 'https://example.org/en/features/?ref=test');
  assert.equal(scrolledSectionUrl(document, next!, 'en', 600, false), undefined);
  assert.equal(scrolledSectionUrl(document, url, 'en', 600, true)?.pathname, '/en/faq/');
});

test('workspace demo switches panels and tabs without executing commands', () => {
  const { document } = parseHTML(`<html><body><div data-workspace-demo>
    <div data-workspace-controls hidden><button data-workspace-tab="terminal" aria-pressed="true"></button><button data-workspace-tab="git" aria-pressed="false"></button></div>
    <button data-workspace-split hidden aria-pressed="false"></button>
    <div data-workspace-layout><div data-workspace-view="terminal"></div><div data-workspace-view="git" hidden><button data-workspace-run></button><div data-workspace-result hidden></div></div><aside data-workspace-pane hidden></aside></div>
  </div></body></html>`);
  setupWorkspaceDemo(document as unknown as Document);
  const root = must(document as unknown as Document, '[data-workspace-demo]');
  must<HTMLButtonElement>(root, '[data-workspace-tab="git"]').click();
  assert.equal(must<HTMLElement>(root, '[data-workspace-view="terminal"]').hidden, true);
  assert.equal(must<HTMLElement>(root, '[data-workspace-view="git"]').hidden, false);
  must<HTMLButtonElement>(root, '[data-workspace-run]').click();
  assert.equal(must<HTMLElement>(root, '[data-workspace-result]').hidden, false);
  const split = must<HTMLButtonElement>(root, '[data-workspace-split]');
  split.click();
  assert.equal(must<HTMLElement>(root, '[data-workspace-pane]').hidden, false);
  assert.equal(split.getAttribute('aria-pressed'), 'true');
  split.click();
  assert.equal(must<HTMLElement>(root, '[data-workspace-pane]').hidden, true);
});

test('contributors exclude automated accounts and deduplicate public profiles', () => {
  const user = (login: string, type = 'User') => ({login, type, avatar_url: 'https://avatars.githubusercontent.com/u/42?v=4'});
  assert.deepEqual(publicContributors([user('dot'), user('OpenAI-Dot'), user('github-actions[bot]','Bot'), user('Krauser-alv'), user('krauser-ALV'), user('new-person')]).map(p=>p.login.toLowerCase()), ['krauser-alv','new-person']);
  assert.equal(publicContributors([{...user('evil'),avatar_url:'https://example.org/u/42'}]).length,0);
});

test('fetch contributors paginates and can expand beyond six without losing credits', async () => {
  const { document } = parseHTML(`<html><body><section data-contributors data-role="Contributor" data-more="See all {count}" data-less="Show fewer"><div data-contributor-list>
    <a data-contributor-handle="JoseVale99"><img alt="Jose"><div><strong>Jose</strong><span data-handle>@JoseVale99</span><small>Maintainer</small></div></a></div>
    <button data-contributor-more hidden></button></section></body></html>`);
  const people = Array.from({length:8},(_,i)=>({login:'person-'+i,type:'User',avatar_url:'https://avatars.githubusercontent.com/u/'+(i+1)}));
  const request = (async () => ({ok:true,json:async()=>people}) as Response) as typeof fetch;
  await setupContributors(document as unknown as Document,request);
  const root=must(document as unknown as Document,'[data-contributors]');
  assert.equal(root.querySelectorAll('[data-contributor-handle]').length,9);
  assert.equal(root.querySelectorAll('[data-contributor-handle]:not([hidden])').length,6);
  must<HTMLButtonElement>(root,'[data-contributor-more]').click();
  assert.equal(root.querySelectorAll('[data-contributor-handle]:not([hidden])').length,9);
  must<HTMLButtonElement>(root,'[data-contributor-more]').click();
  assert.equal(root.querySelectorAll('[data-contributor-handle]:not([hidden])').length,6);
  let calls=0;
  const page=(async () => ({ok:true,json:async()=>++calls===1?Array.from({length:100},(_,i)=>({...people[0],login:'member-'+i})):people}) as Response) as typeof fetch;
  assert.equal((await fetchContributors(page)).length,108);
  assert.equal(calls,2);
});
