/** A sheet as plain text, for showing it inside another note and for export. */
import type { DocNode } from '../types';
import { todaySerial } from './dates';
import { show } from './format';
import { Sheet } from './sheet';

/** The shown values of the top left part that is in use. All rows have the same length. */
export function sheetPreview(content: DocNode, maxRows = 20, maxColumns = 8): string[][] {
  const sheet = new Sheet(content, todaySerial());
  const used = sheet.used();
  if (!used) return [];
  const rows = Math.min(used.bottom + 1, maxRows);
  const cols = Math.min(used.right + 1, maxColumns);
  return Array.from({ length: rows }, (_, row) => Array.from({ length: cols }, (_, col) => sheet.shown(row, col).text));
}

/** Values as shown, but without thousands separators, which other programs may read as decimals. */
export function sheetToCsv(content: DocNode): string {
  const sheet = new Sheet(content, todaySerial());
  const used = sheet.used();
  if (!used) return '';
  const lines: string[] = [];
  for (let row = 0; row <= used.bottom; row++) {
    const fields: string[] = [];
    for (let col = 0; col <= used.right; col++) {
      const { text, kind } = show(sheet.cell(row, col), sheet.value(row, col));
      const plain = kind === 'number' ? text.replace(/,/g, '') : text;
      fields.push(/[",\r\n]|^\s|\s$/.test(plain) ? `"${plain.replace(/"/g, '""')}"` : plain);
    }
    lines.push(fields.join(','));
  }
  return `${lines.join('\r\n')}\r\n`;
}
