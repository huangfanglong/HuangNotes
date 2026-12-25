/** One tooltip for the whole window. `{@attach tip('Back', 'Alt+Left')}` */
import type { Attachment } from 'svelte/attachments';
import { on } from 'svelte/events';

export const tooltip = $state<{ text: string; keys?: string; x: number; y: number; side: 'above' | 'below' | 'right'; shown: boolean }>({
  text: '',
  x: 0,
  y: 0,
  side: 'below',
  shown: false,
});

let timer: ReturnType<typeof setTimeout> | undefined;
let lastHidden = 0;

export function hideTip(): void {
  clearTimeout(timer);
  if (tooltip.shown) lastHidden = Date.now();
  tooltip.shown = false;
}

/** Shows a text at a point, for something that moves with the pointer. */
export function tipAt(text: string, x: number, y: number): void {
  clearTimeout(timer);
  Object.assign(tooltip, { text, keys: undefined, x, y, side: 'below', shown: true });
}

export function tip(text: string, keys?: string, right = false): Attachment<HTMLElement> {
  return (node) => {
    const show = () => {
      const box = node.getBoundingClientRect();
      const side = right ? 'right' : box.bottom > innerHeight - 60 ? 'above' : 'below';
      const x = right ? box.right : box.left + box.width / 2;
      const y = right ? box.top + box.height / 2 : side === 'above' ? box.top : box.bottom;
      Object.assign(tooltip, { text, keys, x, y, side, shown: true });
    };
    // Not with addEventListener: a button that is taken out of the page loses the
    // focus while Svelte is at work on it, and then no state may change.
    const listeners = [
      on(node, 'pointerenter', (event) => {
        if (event.pointerType === 'touch') return;
        clearTimeout(timer);
        // Moving along a toolbar shows the next one at once.
        timer = setTimeout(show, Date.now() - lastHidden < 300 ? 0 : 450);
      }),
      on(node, 'pointerleave', hideTip),
      on(node, 'pointerdown', hideTip),
      // What only the pointer can reach may get the focus back from a dialog.
      on(node, 'focus', () => node.tabIndex >= 0 && node.matches(':focus-visible') && show()),
      on(node, 'blur', hideTip),
    ];
    return () => {
      hideTip();
      for (const off of listeners) off();
    };
  };
}

/** Shortcuts are written `Mod+K`; on a Mac Mod is the command key. */
export const mac = /Mac|iPhone|iPad/.test(globalThis.navigator?.platform ?? '');

export function keys(shortcut: string): string {
  const arrows: Record<string, string> = { ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓' };
  const names: Record<string, string> = mac ? { Mod: '⌘', Alt: '⌥', Shift: '⇧', Enter: '↩' } : { Mod: 'Ctrl' };
  return shortcut
    .split('+')
    .map((key) => names[key] ?? arrows[key] ?? key)
    .join(mac ? '' : '+');
}

export function matches(event: KeyboardEvent, shortcut: string): boolean {
  const parts = shortcut.split('+');
  const key = parts.at(-1)!;
  const mod = mac ? event.metaKey : event.ctrlKey;
  return (
    parts.includes('Mod') === mod &&
    parts.includes('Shift') === event.shiftKey &&
    parts.includes('Alt') === event.altKey &&
    (event.key.toLowerCase() === key.toLowerCase() || event.code === `Key${key}` || event.code === key)
  );
}
