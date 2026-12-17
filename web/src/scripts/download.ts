import type { OperatingSystem } from '../lib/release.ts';

interface DownloadOptions {
  userAgent?: string;
  clipboard?: Pick<Clipboard, 'writeText'>;
}

export function detectOperatingSystem(userAgent: string): OperatingSystem | null {
  if (/Android|iPhone|iPad|Mobile|CrOS/i.test(userAgent)) return null;
  if (/Windows/i.test(userAgent)) return 'windows';
  if (/Macintosh|Mac OS X/i.test(userAgent)) return 'macos';
  if (/Linux/i.test(userAgent)) return 'linux';
  return null;
}

export function setupDownloads(root: HTMLElement, options: DownloadOptions = {}): void {
  if (root.dataset.ready === 'true') return;
  root.dataset.ready = 'true';

  const os = detectOperatingSystem(options.userAgent ?? navigator.userAgent);
  const picker = root.querySelector<HTMLElement>('[data-os-picker]');
  const select = picker?.querySelector('select');
  if (picker && select) {
    const groups = root.querySelectorAll<HTMLElement>('[data-os-group]');
    const initial = Array.from(select.options).find(option => option.value === os);
    (initial ?? select.options[0]).selected = true;

    function filterDownloads(value: string) {
      root.toggleAttribute('data-filtered', Boolean(value));
      groups.forEach(group => {
        group.hidden = Boolean(value) && group.dataset.osGroup !== value;
      });
    }

    select.addEventListener('change', () => filterDownloads(select.value));
    filterDownloads(select.value);
    picker.hidden = false;
  }

  if (os) {
    const group = root.querySelector<HTMLElement>(`[data-os-group="${os}"]`);
    const status = root.querySelector<HTMLElement>('[data-os-status]');
    if (group && status) {
      group.dataset.suggested = 'true';
      group.querySelector<HTMLElement>('[data-suggested-badge]')?.removeAttribute('hidden');
      const name = group.querySelector('h3')?.textContent ?? os;
      status.textContent = (root.dataset.suggestedText ?? '{os}').replace('{os}', name);
    }
  }

  const clipboard = options.clipboard ?? navigator.clipboard;
  root.querySelectorAll<HTMLButtonElement>('[data-copy]').forEach((button) => {
    button.addEventListener('click', async () => {
      const status = button.closest('[data-package]')?.querySelector<HTMLElement>('[data-copy-status]');
      if (!status) return;
      status.textContent = '';
      delete status.dataset.state;
      try {
        await clipboard.writeText(button.dataset.copy ?? '');
        status.textContent = root.dataset.copiedText ?? 'Copied.';
        status.dataset.state = 'copied';
      } catch {
        status.textContent = root.dataset.copyErrorText ?? 'Copy failed.';
        status.dataset.state = 'error';
      }
    });
  });
}
