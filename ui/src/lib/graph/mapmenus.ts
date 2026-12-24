/** Context menus of a relation map. */
import type { MenuEntry } from '../ui/menu.svelte';

type Run = () => unknown;

export function relationMenu(on: { edit: Run; turn: Run; remove: Run }, readonly: boolean): MenuEntry[] {
  if (readonly) return [];
  return [
    { label: 'Change the words', icon: 'pencil-simple', shortcut: 'Enter', run: on.edit },
    { label: 'Turn around', icon: 'arrows-clockwise', run: on.turn },
    'line',
    { label: 'Remove the relation', icon: 'trash', shortcut: 'Delete', danger: true, run: on.remove },
  ];
}

export function cardMenu(on: { open: (beside: boolean) => unknown; relate: Run; remove: Run }, is: { there: boolean; alone: boolean; selected: number; readonly: boolean }): MenuEntry[] {
  const open: MenuEntry[] = [
    { label: 'Open beside', icon: 'square-split-horizontal', shortcut: 'Enter', disabled: !is.there, run: () => on.open(true) },
    { label: 'Open', icon: 'arrow-right', disabled: !is.there, run: () => on.open(false) },
  ];
  if (is.readonly) return open;
  return [
    ...open,
    { label: 'Relate to', icon: 'graph', disabled: !is.there || is.alone, run: on.relate },
    'line',
    { label: is.selected > 1 ? `Take ${is.selected} off the map` : 'Take off the map', icon: 'x', shortcut: 'Delete', run: on.remove },
  ];
}

export function textMenu(on: { edit: Run; remove: Run }, readonly: boolean): MenuEntry[] {
  if (readonly) return [];
  return [
    { label: 'Edit', icon: 'pencil-simple', shortcut: 'Enter', run: on.edit },
    { label: 'Remove', icon: 'x', shortcut: 'Delete', run: on.remove },
  ];
}

export function groundMenu(on: { notes: Run; text: Run; fit: Run }, readonly: boolean): MenuEntry[] {
  const fit: MenuEntry = { label: 'Show everything', icon: 'frame-corners', shortcut: 'Mod+0', run: on.fit };
  if (readonly) return [fit];
  return [{ label: 'Add notes here', icon: 'plus', run: on.notes }, { label: 'Add a text here', icon: 'text-aa', run: on.text }, 'line', fit];
}
