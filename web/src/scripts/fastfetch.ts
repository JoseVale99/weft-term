import { detectOperatingSystem } from './download.ts';

export function setupFastfetch(root: HTMLElement, device: {
  userAgent: string;
  width: number;
  height: number;
  threads?: number;
}) {
  const detected = detectOperatingSystem(device.userAgent);
  const buttons = root.querySelectorAll<HTMLButtonElement>('[data-system]');
  const output = root.querySelector<HTMLElement>('[data-output]')!;

  function select(system: string) {
    for (const button of buttons) {
      button.setAttribute('aria-pressed', String(button.dataset.system === system));
    }
    for (const logo of root.querySelectorAll<HTMLElement>('[data-logo]')) {
      logo.hidden = logo.dataset.logo !== system;
    }
    root.querySelector('[data-os]')!.textContent =
      root.querySelector(`[data-system="${system}"]`)!.textContent;
    const local = system === detected;
    root.querySelector<HTMLElement>('[data-source]')!.textContent =
      (local ? root.dataset.local : root.dataset.example) ?? '';
    root.querySelector('[data-screen]')!.textContent = local && device.width && device.height
      ? `${device.width} × ${device.height}` : local ? '—' : '1920 × 1080';
    root.querySelector('[data-threads]')!.textContent = local ? String(device.threads || '—') : '8';
  }

  function play() {
    root.classList.remove('playing');
    void output.offsetWidth;
    root.classList.add('playing');
  }

  select(detected ?? 'linux');
  for (const button of buttons) {
    button.onclick = () => {
      select(button.dataset.system!);
      play();
    };
  }
  root.querySelector<HTMLButtonElement>('[data-replay]')!.onclick = play;
  root.querySelector<HTMLElement>('[data-controls]')!.hidden = false;
  return play;
}
