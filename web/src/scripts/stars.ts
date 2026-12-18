const validCount = (count: unknown): count is number =>
  typeof count === 'number' && Number.isSafeInteger(count) && count >= 0;

export async function showStars(link: HTMLAnchorElement, request = fetch) {
  const badge = link.querySelector<HTMLElement>('[data-stars]');
  const value = badge?.querySelector('span');
  if (!badge || !value) return;

  const path = new URL(link.href).pathname;
  const key = 'weft:stars:' + path;
  function display(count: number) {
    value!.textContent = String(count);
    badge!.hidden = false;
    link.setAttribute('aria-label', link.dataset.starLabel!.replace('{count}', String(count)));
  }

  try {
    const cached = JSON.parse(sessionStorage.getItem(key) ?? 'null');
    if (validCount(cached?.count)) {
      display(cached.count);
      if (Date.now() < cached.expires) return;
    }
  } catch {
    // Storage can be disabled in private browsing.
  }

  try {
    const response = await request('https://api.github.com/repos' + path, {
      credentials: 'omit',
      signal: AbortSignal.timeout(5000),
    });
    if (!response.ok) return;
    const count = (await response.json()).stargazers_count;
    if (!validCount(count)) return;
    display(count);
    sessionStorage.setItem(key, JSON.stringify({ count, expires: Date.now() + 900_000 }));
  } catch {
    // Keep the cached count or the plain repository link when offline.
  }
}
