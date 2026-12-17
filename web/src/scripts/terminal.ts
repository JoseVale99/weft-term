export interface TerminalOptions {
  reducedMotion?: boolean;
  wait?: (milliseconds: number) => Promise<void>;
}

const defaultWait = (milliseconds: number) => new Promise<void>((resolve) => setTimeout(resolve, milliseconds));

export async function animateTerminal(root: HTMLElement, options: TerminalOptions = {}): Promise<void> {
  const staticRoot = root.querySelector<HTMLElement>('[data-terminal-static]');
  const liveRoot = root.querySelector<HTMLElement>('[data-terminal-live]');
  if (!staticRoot || !liveRoot || options.reducedMotion || root.dataset.running === 'true') return;

  const steps = Array.from(staticRoot.querySelectorAll<HTMLElement>('[data-demo-step]'));
  const wait = options.wait ?? defaultWait;
  root.dataset.running = 'true';
  staticRoot.hidden = true;
  liveRoot.hidden = false;

  try {
    for (const source of steps) {
      const step = source.cloneNode(true) as HTMLElement;
      const command = step.querySelector<HTMLElement>('[data-demo-command]');
      const output = step.querySelector<HTMLElement>('[data-demo-output]');
      if (!command || !output) continue;
      const text = command.textContent ?? '';
      command.textContent = '';
      output.hidden = true;
      liveRoot.append(step);
      for (const character of text) {
        command.textContent += character;
        await wait(24);
      }
      output.hidden = false;
      await wait(180);
    }
  } finally {
    delete root.dataset.running;
    staticRoot.hidden = false;
    liveRoot.hidden = true;
    liveRoot.replaceChildren();
  }
}
