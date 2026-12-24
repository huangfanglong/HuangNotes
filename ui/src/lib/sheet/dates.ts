/**
 * Dates as day numbers. Day 0 is 30 December 1899, which gives the numbers
 * Excel and Google Sheets use from March 1900 on. Earlier days are negative, so
 * a story can be set in any century. The Gregorian calendar runs backwards
 * through all of them.
 */

const UNIX_DAY = 25569;
const FIRST = 1;
const LAST = 9999;

export interface CalendarDay {
  year: number;
  month: number;
  day: number;
}

/** Months and days may run over: month 14 is February of the next year. */
export function toSerial(year: number, month: number, day: number): number {
  const over = Math.floor((month - 1) / 12);
  const m = month - over * 12;
  // Counting years from March puts the leap day last.
  const y = year + over - (m <= 2 ? 1 : 0);
  const era = Math.floor(y / 400);
  const yearOfEra = y - era * 400;
  const dayOfYear = Math.floor((153 * (m + (m > 2 ? -3 : 9)) + 2) / 5) + day - 1;
  const dayOfEra = yearOfEra * 365 + Math.floor(yearOfEra / 4) - Math.floor(yearOfEra / 100) + dayOfYear;
  return era * 146097 + dayOfEra - 719468 + UNIX_DAY;
}

export function fromSerial(serial: number): CalendarDay {
  const z = Math.floor(serial) - UNIX_DAY + 719468;
  const era = Math.floor(z / 146097);
  const dayOfEra = z - era * 146097;
  const yearOfEra = Math.floor(
    (dayOfEra - Math.floor(dayOfEra / 1460) + Math.floor(dayOfEra / 36524) - Math.floor(dayOfEra / 146096)) / 365,
  );
  const dayOfYear = dayOfEra - (365 * yearOfEra + Math.floor(yearOfEra / 4) - Math.floor(yearOfEra / 100));
  const mp = Math.floor((5 * dayOfYear + 2) / 153);
  const day = dayOfYear - Math.floor((153 * mp + 2) / 5) + 1;
  const month = mp < 10 ? mp + 3 : mp - 9;
  return { year: yearOfEra + era * 400 + (month <= 2 ? 1 : 0), month, day };
}

function daysInMonth(year: number, month: number): number {
  return toSerial(year, month + 1, 1) - toSerial(year, month, 1);
}

const SMALLEST = toSerial(FIRST, 1, 1);
const LARGEST = toSerial(LAST, 12, 31);

export function isDay(serial: number): boolean {
  return serial >= SMALLEST && serial < LARGEST + 1;
}

/** The same day some months on, or the last day of a month that is too short. */
export function addMonths(serial: number, months: number): number {
  const { year, month, day } = fromSerial(serial);
  const first = fromSerial(toSerial(year, month + months, 1));
  return toSerial(first.year, first.month, Math.min(day, daysInMonth(first.year, first.month)));
}

export function showDate(serial: number): string {
  const { year, month, day } = fromSerial(serial);
  const two = (n: number) => String(n).padStart(2, '0');
  return `${String(year).padStart(4, '0')}-${two(month)}-${two(day)}`;
}

export function todaySerial(now = new Date()): number {
  return toSerial(now.getFullYear(), now.getMonth() + 1, now.getDate());
}

const MONTHS = [
  'january', 'february', 'march', 'april', 'may', 'june',
  'july', 'august', 'september', 'october', 'november', 'december',
];

function monthNumber(name: string): number {
  const start = name.toLowerCase();
  return MONTHS.findIndex((month) => month.startsWith(start)) + 1;
}

function check(year: number, month: number, day: number): number | null {
  if (year < FIRST || month < 1 || month > 12 || day < 1 || day > daysInMonth(year, month)) return null;
  return toSerial(year, month, day);
}

interface Written {
  year: string;
  month: string;
  day: string;
}

/** The forms a date can be typed in. */
const FORMS = [
  /^(?<year>\d{4})([-/.])(?<month>\d{1,2})\2(?<day>\d{1,2})$/d,
  /^(?<day>\d{1,2})[ -](?<month>[A-Za-z]{3,9})\.?,?[ -](?<year>\d{4})$/d,
  /^(?<month>[A-Za-z]{3,9})\.? (?<day>\d{1,2}),? (?<year>\d{4})$/d,
  /^(?<year>\d{4})年(?<month>\d{1,2})月(?<day>\d{1,2})日$/d,
];

/**
 * Reads a typed date. Forms like 5/6/2026 stay text: which number is the month
 * depends on the reader, and a synced sheet must not change with the device.
 */
export function parseDate(text: string): number | null {
  // Most texts aren't dates, and this is asked for every cell.
  if (text.length < 8 || !/\d/.test(text)) return null;
  for (const form of FORMS) {
    const parts = form.exec(text)?.groups as Written | undefined;
    if (!parts) continue;
    const month = /\d/.test(parts.month) ? Number(parts.month) : monthNumber(parts.month);
    return check(Number(parts.year), month, Number(parts.day));
  }
  return null;
}

/** Gives a word the capitals of another: DEC for a list that began with NOV. */
export function sameCase(sample: string, word: string): string {
  if (sample === sample.toLowerCase()) return word.toLowerCase();
  if (sample === sample.toUpperCase()) return word.toUpperCase();
  return word[0]!.toUpperCase() + word.slice(1);
}

/** Writes a date the way another one was typed. */
export function dateLike(typed: string, serial: number): string {
  const found = FORMS.map((form) => form.exec(typed)).find(Boolean);
  if (!found || !isDay(serial)) return showDate(serial);
  const date = fromSerial(serial);
  const old = found.groups as unknown as Written;
  const numeric = FORMS[0]!.test(typed);
  // 2026-12-31 is followed by 2027-01-01, but 31 Dec 2026 by 1 Jan 2027.
  const digits = (part: string, n: number) =>
    String(n).padStart(part.startsWith('0') || (numeric && part.length === 2) ? 2 : 1, '0');
  const name = MONTHS[date.month - 1]!;
  const written: Written = {
    year: String(date.year).padStart(4, '0'),
    month: /\d/.test(old.month) ? digits(old.month, date.month) : sameCase(old.month, old.month.length > 4 ? name : name.slice(0, 3)),
    day: digits(old.day, date.day),
  };
  const places = Object.entries(found.indices!.groups!).sort((a, b) => b[1][0] - a[1][0]);
  let out = typed;
  for (const [part, [start, end]] of places) out = out.slice(0, start) + written[part as keyof Written] + out.slice(end);
  return out;
}
