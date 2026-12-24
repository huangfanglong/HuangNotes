/**
 * Cells on the clipboard. Other programs get tab-separated text and an HTML
 * table; this app adds the cells themselves, so formulas can shift.
 */
import type { Cell } from './content';
import type { Block } from './edits';
import type { Shown } from './format';
import { parseNumber } from './values';

export const TYPE = 'application/x-huangnotes-sheet';

export interface Copied {
  cell: Cell | undefined;
  shown: Shown;
}

/** Excel and Google Sheets put quotes around a cell only when it needs them. */
function quoted(text: string): string {
  return /[\t\r\n]|^"/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
}

export function writeText(rows: Copied[][]): string {
  return rows.map((row) => row.map(({ shown }) => quoted(shown.text)).join('\t')).join('\r\n');
}

function escape(text: string): string {
  return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

export function writeHtml(rows: Copied[][]): string {
  const td = ({ cell, shown }: Copied) => {
    const style = [
      cell?.bold && 'font-weight:700',
      cell?.align && `text-align:${cell.align}`,
      // Keeps Excel from turning 007 into 7.
      shown.kind === 'text' && parseNumber(shown.text) !== null && "mso-number-format:'\\@'",
    ].filter(Boolean);
    // Excel would start a new cell at a plain line break.
    const text = escape(shown.text).replace(/\r\n|\r|\n/g, '<br style="mso-data-placement:same-cell">');
    return `<td${style.length ? ` style="${style.join(';')}"` : ''}>${text}</td>`;
  };
  return `<table>${rows.map((row) => `<tr>${row.map(td).join('')}</tr>`).join('')}</table>`;
}

/** The place behind the closing quote of a quoted cell, or -1 if this isn't one. */
function closing(text: string, at: number): number {
  if (text[at] !== '"') return -1;
  for (let i = text.indexOf('"', at + 1); i >= 0; i = text.indexOf('"', i + 2)) {
    if (text[i + 1] === '"') continue;
    return i + 1 === text.length || '\t\r\n'.includes(text[i + 1]!) ? i + 1 : -1;
  }
  return -1;
}

/**
 * Reads tab-separated text. Quotes are taken away only where they hold a tab, a
 * line break or a doubled quote: a line of dialogue keeps its own.
 */
export function readText(text: string): string[][] {
  const rows: string[][] = [[]];
  let at = 0;
  for (;;) {
    let end = closing(text, at);
    let value = text.slice(at + 1, end - 1);
    if (end >= 0 && /[\t\r\n]|""/.test(value)) {
      value = value.replace(/""/g, '"').replace(/\r\n?/g, '\n');
    } else {
      end = at;
      while (end < text.length && !'\t\r\n'.includes(text[end]!)) end++;
      value = text.slice(at, end);
    }
    rows.at(-1)!.push(value);
    if (end >= text.length) break;
    if (text[end] !== '\t') rows.push([]);
    at = end + (text.startsWith('\r\n', end) ? 2 : 1);
  }
  // Excel ends the last row with a line break as well.
  const last = rows.at(-1)!;
  if (rows.length > 1 && last.length === 1 && !last[0]) rows.pop();
  return rows;
}

const ENTITIES: Record<string, string> = {
  amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ', ensp: ' ', emsp: ' ', thinsp: ' ', shy: '',
  ndash: '–', mdash: '—', lsquo: '‘', rsquo: '’', sbquo: '‚', ldquo: '“', rdquo: '”', bdquo: '„', laquo: '«',
  raquo: '»', hellip: '…', bull: '•', middot: '·', copy: '©', reg: '®', trade: '™', deg: '°', times: '×', euro: '€',
};

function decode(text: string): string {
  return text.replace(/&(?:#(\d{1,7})|#x([\da-f]{1,6})|(\w{2,8}));/gi, (all, dec?: string, hex?: string, name?: string) => {
    if (name) return ENTITIES[name] ?? all;
    const code = dec ? Number(dec) : Number.parseInt(hex!, 16);
    return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code).replace('\u00a0', ' ') : '';
  });
}

const TAG = /<!--[\s\S]*?-->|<(style|script|head|title)\b[\s\S]*?<\/\1\s*>|<(\/?)([a-z][\w:-]*)((?:"[^"]*"|'[^']*'|[^'">])*)>/gi;
const BLOCKS = new Set(['p', 'div', 'li', 'tr', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'blockquote', 'pre']);

function attribute(source: string, name: string): string {
  const m = new RegExp(`(?:^|\\s)${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s"'>]+))`, 'i').exec(source);
  return m ? (m[1] ?? m[2] ?? m[3] ?? '') : '';
}

const spans = (value: string) => Math.max(1, Math.min(1000, Number.parseInt(value, 10) || 1));

/**
 * The cells of the one table that `html` consists of, or null if there is other
 * text as well. It reads the text of the clipboard only; nothing in it is run
 * or loaded.
 */
export function readHtml(html: string): Cell[][] | null {
  const rows: (Cell | undefined)[][] = [];
  let row = -1;
  let depth = 0;
  let open: { text: string; bold: boolean; align: string; row: number; col: number } | null = null;

  const close = () => {
    if (!open) return;
    const v = open.text.replace(/ *\n */g, '\n').trim();
    const bold = open.bold && v ? { bold: true } : {};
    // Excel aligns every number to the right, which they are here anyway.
    const align = open.align === 'center' && v ? { align: 'center' as const } : {};
    rows[open.row]![open.col] = { v, ...bold, ...align };
    open = null;
  };
  const start = (attributes: string, heading: boolean) => {
    close();
    if (row < 0) rows[++row] = [];
    const cells = rows[row]!;
    let col = 0;
    while (cells[col]) col++;
    for (let r = 0; r < spans(attribute(attributes, 'rowspan')); r++) {
      for (let c = 0; c < spans(attribute(attributes, 'colspan')); c++) (rows[row + r] ??= [])[col + c] = {};
    }
    const style = attribute(attributes, 'style');
    const align = /text-align:\s*(\w+)/i.exec(style)?.[1] ?? attribute(attributes, 'align');
    open = { text: '', bold: heading || /font-weight:\s*(?:bold|[6-9]00)/i.test(style), align: align.toLowerCase(), row, col };
  };

  let done = 0;
  const text = (end: number) => {
    const part = html.slice(done, end);
    if (open) open.text += decode(part.replace(/[ \t\r\n]+/g, ' '));
    return Boolean(open) || !decode(part).trim();
  };
  for (const tag of html.matchAll(TAG)) {
    if (!text(tag.index)) return null;
    done = tag.index + tag[0].length;
    const ends = tag[2] === '/';
    const name = tag[3]?.toLowerCase() ?? '';
    const cell = open as { text: string; bold: boolean } | null;
    if (name === 'table') depth += ends ? -1 : 1;
    if (depth === 1 && name === 'tr' && !ends) {
      close();
      rows[++row] ??= [];
    } else if (depth === 1 && (name === 'td' || name === 'th')) {
      if (ends) close();
      else start(tag[4]!, name === 'th');
    } else if (depth === 0) {
      close();
    } else if (cell) {
      if (name === 'br') cell.text += '\n';
      else if (BLOCKS.has(name) && cell.text.trim() && !cell.text.endsWith('\n')) cell.text += '\n';
      else if ((name === 'b' || name === 'strong') && !ends && !cell.text.trim()) cell.bold = true;
    }
  }
  if (!text(html.length) || !rows.some((cells) => cells.length)) return null;
  const width = rows.reduce((most, cells) => Math.max(most, cells.length), 0);
  return Array.from(rows, (cells = []) => Array.from({ length: width }, (_, col) => cells[col] ?? {}));
}

/** What other programs put on the clipboard. */
export function readForeign(html: string, text: string): Block | null {
  const table = html ? readHtml(html) : null;
  const lines = text ? readText(text) : null;
  if (!table) return lines && { rows: lines.map((cells) => cells.map((v) => ({ v }))) };
  const alike = lines?.length === table.length && lines.every((cells, i) => cells.length === table[i]!.length);
  // The plain text keeps spaces and line breaks exactly. The table adds the looks.
  return { rows: alike ? table.map((cells, i) => cells.map((cell, j) => ({ ...cell, v: lines[i]![j]! }))) : table };
}
