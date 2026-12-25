/** Opens a menu at a control or at the pointer. MenuHost draws it. */
import { hideTip } from './tip.svelte';

export interface MenuItem {
  label: string;
  icon?: string;
  shortcut?: string;
  checked?: boolean;
  danger?: boolean;
  disabled?: boolean;
  run?: () => unknown;
  items?: MenuEntry[];
}

export type MenuEntry = MenuItem | 'line' | { heading: string };

export const menu = $state<{ entries: MenuEntry[]; x: number; y: number; open: boolean; right: boolean; focus: HTMLElement | null }>({
  entries: [],
  x: 0,
  y: 0,
  open: false,
  right: false,
  focus: null,
});

export function openMenu(at: MouseEvent | HTMLElement, entries: MenuEntry[], align: 'left' | 'right' = 'left'): void {
  let x: number;
  let y: number;
  if (at instanceof HTMLElement) {
    const box = at.getBoundingClientRect();
    x = align === 'right' ? box.right : box.left;
    y = box.bottom + 4;
  } else {
    at.preventDefault();
    at.stopPropagation();
    x = at.clientX;
    y = at.clientY;
  }
  Object.assign(menu, { entries, x, y, open: true, right: align === 'right', focus: document.activeElement });
}

export function closeMenu(): void {
  if (!menu.open) return;
  menu.open = false;
  menu.focus?.focus?.();
  // The button that gets the focus back was understood already.
  hideTip();
}
