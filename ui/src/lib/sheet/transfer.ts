/** Copying, cutting and pasting, between sheets and with other programs. */
import type { Range } from './address';
import { TYPE, readForeign, writeHtml, writeText, type Copied } from './clipboard';
import { asCell, type Cell } from './content';
import { landing, moveCells, pasteCells, reach, type Block } from './edits';
import { over } from './selection';
import type { SheetView } from './view.svelte';

/** What this app puts on the clipboard for itself. */
interface Parcel {
  id: string;
  from: { row: number; col: number };
  rows: (Cell | null)[][];
}

/** The last parcel, for a menu that can only read text and HTML back. */
let last: { text: string; parcel: Parcel } | null = null;
let count = 0;

/** Whole rows and columns end with the last cell that is in use. */
function copied(view: SheetView): Range {
  const { range, selection, sheet } = view;
  const { whole } = selection;
  const used = whole ? sheet.used() : null;
  if (!used) return whole ? { ...range, bottom: range.top, right: range.left } : range;
  return {
    ...range,
    bottom: whole === 'rows' ? range.bottom : Math.max(range.top, Math.min(range.bottom, used.bottom)),
    right: whole === 'columns' ? range.right : Math.max(range.left, Math.min(range.right, used.right)),
  };
}

export function copyCells(view: SheetView, data: DataTransfer, cut: boolean): void {
  const { sheet } = view;
  const range = copied(view);
  const rows: Copied[][] = [];
  for (let row = range.top; row <= range.bottom; row++) {
    const cells: Copied[] = [];
    for (let col = range.left; col <= range.right; col++) cells.push({ cell: sheet.cell(row, col), shown: sheet.shown(row, col) });
    rows.push(cells);
  }
  const id = `${Date.now().toString(36)} ${++count}`;
  const parcel: Parcel = {
    id,
    from: { row: range.top, col: range.left },
    rows: rows.map((cells) => cells.map(({ cell }) => cell ?? null)),
  };
  const text = writeText(rows);
  data.setData('text/plain', text);
  data.setData('text/html', writeHtml(rows));
  data.setData(TYPE, JSON.stringify(parcel));
  last = { text: unify(text), parcel };
  view.cut = cut && !view.readonly ? { range, id } : null;
}

/** Clipboards change line ends on the way. */
function unify(text: string): string {
  return text.replace(/\r\n?/g, '\n');
}

function openParcel(json: string): Parcel | null {
  try {
    const { id, from, rows } = JSON.parse(json) as Parcel;
    if (typeof id !== 'string' || !Number.isInteger(from.row) || !Number.isInteger(from.col) || !rows.length) return null;
    return { id, from, rows: rows.map((cells) => cells.map((cell) => asCell(cell) ?? null)) };
  } catch {
    return null;
  }
}

export function pasteFrom(view: SheetView, data: DataTransfer): void {
  const own = data.getData(TYPE);
  const parcel = own ? openParcel(own) : null;
  if (parcel) pasteParcel(view, parcel);
  else pasteText(view, data.getData('text/html'), data.getData('text/plain'));
}

/** Pastes what a menu could read. If the text is what was copied here last, formulas come along. */
export function pasteText(view: SheetView, html: string, text: string): void {
  if (html && last && unify(text) === last.text) return pasteParcel(view, last.parcel);
  const block = readForeign(html, text);
  if (block) paste(view, block);
}

function pasteParcel(view: SheetView, { id, from, rows }: Parcel): void {
  const { cut } = view;
  if (cut?.id === id) {
    const { row, col } = { row: view.range.top, col: view.range.left };
    const { range } = cut;
    const after = over({ top: row, left: col, bottom: row + range.bottom - range.top, right: col + range.right - range.left });
    if (view.change((draft) => moveCells(draft, range, { row, col }), after)) view.select(after, after.active);
    view.cut = null;
    return;
  }
  paste(view, { from, rows: rows.map((cells) => cells.map((cell) => cell ?? undefined)) });
}

function paste(view: SheetView, block: Block): void {
  const { whole } = view.selection;
  const target = { ...reach(view.sheet, view.range, whole) };
  // Several rows go into a whole column once. Only a single one repeats.
  if (whole && whole !== 'rows' && block.rows.length > 1) target.bottom = target.top;
  if (whole && whole !== 'columns' && block.rows.some((cells) => cells.length > 1)) target.right = target.left;
  const range = landing(block, target);
  const after = over(range);
  view.change((draft) => pasteCells(draft, block, range), after);
  view.select(after, after.active);
}
