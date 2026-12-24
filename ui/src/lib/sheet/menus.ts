/** The menus of cells, rows and columns. */
import type { MenuEntry, MenuItem } from '../ui/menu.svelte';
import { columnName, height, width } from './address';
import * as commands from './commands';
import type { Format } from './content';
import type { Axis } from './references';
import type { SheetView } from './view.svelte';

export interface MenuActions {
  clip: (what: 'copy' | 'cut') => void;
  paste: () => void;
  askWidth: () => void;
}

export const FORMATS: { value: Format; label: string }[] = [
  { value: 'plain', label: 'As typed' },
  { value: 'number', label: 'Number' },
  { value: 'percent', label: 'Percent' },
  { value: 'date', label: 'Date' },
  { value: 'text', label: 'Text' },
];

const counted = (n: number, one: string) => (n === 1 ? one : `${n} ${one}s`);

/** Freezing more than this would leave little of the window. */
const MOST_FROZEN = { row: 12, col: 6 };

function freezing(view: SheetView, axis: Axis): MenuItem[] {
  const { shape } = view;
  const now = axis === 'row' ? shape.frozenRows : shape.frozenColumns;
  const count = (axis === 'row' ? view.range.bottom : view.range.right) + 1;
  const name = axis === 'row' ? String : (n: number) => columnName(n - 1);
  const what = `Freeze ${axis === 'row' ? 'row' : 'column'}${count === 1 ? ` ${name(1)}` : `s ${name(1)} to ${name(count)}`}`;
  const items: MenuItem[] = [];
  if (count !== now) items.push({ label: what, icon: 'push-pin', disabled: count > MOST_FROZEN[axis], run: () => commands.freeze(view, axis, count) });
  if (now) items.push({ label: `Unfreeze ${axis === 'row' ? 'rows' : 'columns'}`, run: () => commands.freeze(view, axis, 0) });
  return items;
}

/** The menu for what is selected. A single cell inside it counts as all of it. */
export function menuFor(view: SheetView, { clip, paste, askWidth }: MenuActions): MenuEntry[] {
  const { range, readonly } = view;
  const { whole } = view.selection;
  const copy: MenuItem = { label: 'Copy', icon: 'copy', shortcut: 'Mod+C', run: () => clip('copy') };
  if (readonly) return [copy];

  const rows = counted(height(range), 'row');
  const columns = counted(width(range), 'column');
  const add = (axis: Axis, side: 'before' | 'after', label: string): MenuItem => ({ label, run: () => commands.insert(view, axis, side) });
  const rowItems = [add('row', 'before', `${rows} above`), add('row', 'after', `${rows} below`)];
  const columnItems = [add('col', 'before', `${columns} to the left`), add('col', 'after', `${columns} to the right`)];
  const title = (item: MenuItem): MenuItem => ({ ...item, label: `Insert ${item.label}` });
  const sort: MenuItem[] = [
    { label: 'Sort A to Z', run: () => commands.sort(view, false) },
    { label: 'Sort Z to A', run: () => commands.sort(view, true) },
  ];
  const several = height(range) > 1 || width(range) > 1;

  const entries: MenuEntry[] = [
    { label: 'Cut', icon: 'scissors', shortcut: 'Mod+X', run: () => clip('cut') },
    copy,
    { label: 'Paste', shortcut: 'Mod+V', run: paste },
    'line',
  ];
  if (whole === 'rows') {
    entries.push(...rowItems.map(title), { label: `Delete ${rows}`, icon: 'trash', run: () => commands.remove(view, 'row') });
    entries.push('line', ...freezing(view, 'row'));
  } else if (whole === 'columns') {
    entries.push(...columnItems.map(title), { label: `Delete ${columns}`, icon: 'trash', run: () => commands.remove(view, 'col') });
    entries.push('line', ...sort, 'line');
    entries.push({ label: 'Fit width to text', icon: 'arrows-out-line-horizontal', run: () => commands.fitColumns(view, commands.alike(view, range.left)) });
    entries.push({ label: 'Set width…', run: askWidth }, ...freezing(view, 'col'));
  } else if (whole !== 'all') {
    entries.push({ label: 'Insert', icon: 'plus', items: [...rowItems, ...columnItems].map((item) => ({ ...item, label: item.label.replace(/^./, (c) => c.toUpperCase()) })) });
    entries.push({
      label: 'Delete',
      icon: 'trash',
      items: [
        { label: rows.replace(/^./, (c) => c.toUpperCase()), run: () => commands.remove(view, 'row') },
        { label: columns.replace(/^./, (c) => c.toUpperCase()), run: () => commands.remove(view, 'col') },
      ],
    });
    entries.push('line', ...sort);
    if (several) entries.push({ label: 'Continue the series', run: () => commands.continueSeries(view) });
  }
  if (entries.at(-1) !== 'line') entries.push('line');
  entries.push({ label: 'Clear', shortcut: 'Delete', run: () => commands.clear(view) });
  entries.push({ label: 'Clear formatting', run: () => commands.clearFormat(view) });
  return entries;
}
