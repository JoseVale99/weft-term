import { detectOperatingSystem } from './download.ts';

export function setupFastfetch(root: HTMLElement, device: {
  userAgent: string;
  width: number;
  height: number;
  threads?: number;
}) {
  const os = detectOperatingSystem(device.userAgent);
  if (!os) return;
  const logo = root.querySelector<HTMLElement>(`[data-logo="${os}"]`);
  if (!logo) return; // The original screenshot already shows Fedora.
  const name = os === 'windows' ? 'Windows' : 'macOS';
  logo.hidden = false;
  root.querySelector<HTMLElement>('[data-fetch]')!.dataset.platform = os;
  root.querySelector('img')!.alt = 'Fastfetch · ' + name + ' · Weft';
  root.querySelector('[data-os]')!.textContent = name;
  root.querySelector('[data-screen]')!.textContent =
    device.width && device.height ? `${device.width} × ${device.height}` : '—';
  root.querySelector('[data-threads]')!.textContent = String(device.threads || '—');
}
