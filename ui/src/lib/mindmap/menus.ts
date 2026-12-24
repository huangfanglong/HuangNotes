import { MARKS } from '../marks';
import type { MenuEntry } from '../ui/menu.svelte';
import type { Mindmap } from './mindmap.svelte';
import type { Mark } from './model';

export interface Actions {
  edit: () => void;
  inside: () => void;
  after: () => void;
  link: () => void;
  follow: () => void;
  clipboard: (what: 'copy' | 'cut') => void;
  paste: () => void;
}

export function coloursMenu(map: Mindmap): MenuEntry[] {
  const now = map.topic.color;
  return [
    { label: 'None', checked: !now, run: () => map.colour(undefined) },
    ...MARKS.map((label, i) => ({ label, checked: now === i + 1, run: () => map.colour((i + 1) as Mark) })),
  ];
}

export function topicMenu(map: Mindmap, actions: Actions, can: { edit: boolean; follow: boolean; paste: boolean }): MenuEntry[] {
  const { note, folded, children } = map.topic;
  const root = map.topic === map.root;
  const open: MenuEntry[] = note
    ? [{ label: 'Open the note beside', icon: 'square-split-horizontal', shortcut: 'Mod+Enter', disabled: !can.follow, run: actions.follow }]
    : [];
  const fold: MenuEntry[] =
    children.length && !root ? [{ label: folded ? 'Unfold' : 'Fold', icon: folded ? 'caret-right' : 'caret-down', shortcut: 'Space', run: () => map.fold() }] : [];
  const copy: MenuEntry = { label: 'Copy', icon: 'copy', shortcut: 'Mod+C', run: () => actions.clipboard('copy') };
  if (!can.edit) return [...open, ...fold, copy];
  return [
    { label: 'Edit', icon: 'pencil-simple', shortcut: 'F2', run: actions.edit },
    { label: 'Add a topic inside', icon: 'plus', shortcut: 'Tab', run: actions.inside },
    ...(root ? [] : [{ label: 'Add a topic after it', icon: 'rows', shortcut: 'Enter', run: actions.after }]),
    'line',
    { label: 'Colour', icon: 'palette', items: coloursMenu(map) },
    ...open,
    { label: note ? 'Link another note' : 'Link a note', icon: 'link-simple', run: actions.link },
    ...(note ? [{ label: 'Remove the link', icon: 'link-break', run: () => map.link(undefined) }] : []),
    ...fold,
    'line',
    ...(root ? [] : [{ label: 'Cut', icon: 'scissors', shortcut: 'Mod+X', run: () => actions.clipboard('cut') }]),
    copy,
    { label: 'Paste inside', icon: 'copy-simple', shortcut: 'Mod+V', disabled: !can.paste, run: actions.paste },
    ...(root ? [] : ['line' as const, { label: 'Remove', icon: 'trash', shortcut: 'Delete', danger: true, run: () => map.remove() }]),
  ];
}
