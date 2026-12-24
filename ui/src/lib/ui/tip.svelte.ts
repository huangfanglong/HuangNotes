/** One tooltip for the whole window. `{@attach tip('Back', 'Alt+Left')}` */
import type { Attachment } from 'svelte/attachments';
import { on } from 'svelte/events';

export const tooltip = $state<{ text: string; keys?: string; x: number; y: number; above: boolean; shown: boolean }>({
  text: '',
  x: 0,
  y: 0,
  above: false,
  shown: false,
});

let timer: ReturnType<typeof setTimeout> | undefined;
let lastHidden = 0;

function hide(): void {
  clearTimeout(timer);
  if (tooltip.shown) lastHidden = Date.now();
  tooltip.shown = false;
}

export function tip(text: string, keys?: string): Attachment<HTMLElement> {
  return (node) => {
    const show = () => {
      const box = node.getBoundingClientRect();
      const above = box.bottom > innerHeight - 60;
      Object.assign(tooltip, { text, keys, x: box.left + box.width / 2, y: above ? box.top : box.bottom, above, shown: true });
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
      on(node, 'pointerleave', hide),
      on(node, 'pointerdown', hide),
      // What only the pointer can reach may get the focus back from a dialog.
      on(node, 'focus', () => node.tabIndex >= 0 && node.matches(':focus-visible') && show()),
      on(node, 'blur', hide),
    ];
    return () => {
      hide();
      for (const off of listeners) off();
    };
  };
}

/** Shortcuts are written `Mod+K`; on a Mac Mod is the command key. */
const mac = /Mac|iPhone|iPad/.test(globalThis.navigator?.platform ?? '');

export function keys(shortcut: string): string {
  const names: Record<string, string> = mac
    ? { Mod: '⌘', Alt: '⌥', Shift: '⇧', Enter: '↩' }
    : { Mod: 'Ctrl', Enter: 'Enter' };
  return shortcut
    .split('+')
    .map((key) => names[key] ?? key)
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
