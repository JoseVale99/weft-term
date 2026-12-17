export function setupTheme(doc: Document, save = (theme: string) => localStorage.setItem('weft-theme', theme)) {
  const toggle = doc.querySelector<HTMLButtonElement>('[data-theme-toggle]');
  if (!toggle) return;
  const root = doc.documentElement;
  const sync = () => toggle.setAttribute('aria-pressed', String(root.dataset.theme === 'light'));
  sync();
  toggle.hidden = false;
  toggle.onclick = () => {
    const theme = root.dataset.theme === 'light' ? 'dark' : 'light';
    root.dataset.theme = theme;
    sync();
    try {
      save(theme);
    } catch {
      // Keep the selection for this session when storage is unavailable.
    }
  };
}
