type Contributor = { login: string; avatar_url: string };
const excluded = /^(?:dot|openai[-_]?dot|github[-_]?actions|dependabot|renovate|.*\[bot\]|.*[-_]bot)$/i;
const cacheKey = 'weft:contributors:v1';

export function publicContributors(value: unknown): Contributor[] {
  if (!Array.isArray(value)) return [];
  const unique = new Map<string, Contributor>();
  for (const item of value) {
    if (!item || item.type !== 'User' || typeof item.login !== 'string' ||
      !/^[a-z\d](?:[a-z\d-]{0,38})$/i.test(item.login) || excluded.test(item.login)) continue;
    try {
      const image = new URL(item.avatar_url);
      if (image.protocol !== 'https:' || image.hostname !== 'avatars.githubusercontent.com' || !/^\/u\/\d+$/.test(image.pathname)) continue;
      image.searchParams.set('s', '128');
      unique.set(item.login.toLowerCase(), { login: item.login, avatar_url: image.href });
    } catch { /* Ignore invalid public profile data. */ }
  }
  return [...unique.values()];
}

export async function fetchContributors(request: typeof fetch = fetch) {
  const all: unknown[] = [];
  for (let page = 1; page <= 10; page++) {
    const response = await request('https://api.github.com/repos/JoseVale99/weft-term/contributors?per_page=100&page=' + page, {
      credentials: 'omit', signal: AbortSignal.timeout(5000),
      headers: { Accept: 'application/vnd.github+json' },
    });
    if (!response.ok) throw new Error('Contributor list unavailable');
    const entries: unknown = await response.json();
    if (!Array.isArray(entries)) throw new Error('Invalid contributor list');
    all.push(...entries);
    if (entries.length < 100) break;
  }
  return publicContributors(all);
}

export async function setupContributors(doc: Document, request: typeof fetch = fetch) {
  const root = doc.querySelector<HTMLElement>('[data-contributors]');
  const list = root?.querySelector<HTMLElement>('[data-contributor-list]');
  const template = list?.querySelector<HTMLElement>('[data-contributor-handle]');
  const more = root?.querySelector<HTMLButtonElement>('[data-contributor-more]');
  if (!root || !list || !template || !more) return;
  let expanded = false;
  const update = () => {
    const cards = [...list.querySelectorAll<HTMLElement>('[data-contributor-handle]')];
    list.dataset.many = String(cards.length > 2);
    cards.forEach((card, index) => { card.hidden = !expanded && index >= 6; });
    more.hidden = cards.length <= 6;
    more.textContent = expanded ? root.dataset.less! : root.dataset.more!.replace('{count}', String(cards.length));
    more.setAttribute('aria-expanded', String(expanded));
  };
  const show = (people: Contributor[]) => {
    if (!root.isConnected) return;
    const handles = new Set([...list.querySelectorAll<HTMLElement>('[data-contributor-handle]')].map(c => c.dataset.contributorHandle?.toLowerCase()));
    for (const person of people) {
      const handle = person.login.toLowerCase();
      if (handles.has(handle)) continue;
      const card = template.cloneNode(true) as HTMLAnchorElement;
      card.dataset.contributorHandle = person.login;
      card.href = 'https://github.com/' + person.login;
      const img = card.querySelector('img')!;
      img.src = person.avatar_url;
      img.alt = person.login;
      img.loading = 'lazy';
      img.referrerPolicy = 'no-referrer';
      card.querySelector('strong')!.textContent = person.login;
      card.querySelector('[data-handle]')!.textContent = '@' + person.login;
      card.querySelector('small')!.textContent = root.dataset.role!;
      list.append(card);
      handles.add(handle);
    }
    update();
  };
  more.onclick = () => { expanded = !expanded; update(); };
  update();
  try {
    const saved = JSON.parse(sessionStorage.getItem(cacheKey) ?? 'null');
    if (saved?.expires > Date.now() && Array.isArray(saved.people)) {
      show(publicContributors(saved.people.map((p: Contributor) => ({...p, type:'User'}))));
      return;
    }
  } catch { /* Private browsing can block storage. */ }
  try {
    const people = await fetchContributors(request);
    show(people);
    try { sessionStorage.setItem(cacheKey, JSON.stringify({people, expires: Date.now() + 15 * 60 * 1000})); } catch {}
  } catch { /* Keep the verified static contributors if GitHub is unavailable. */ }
}
