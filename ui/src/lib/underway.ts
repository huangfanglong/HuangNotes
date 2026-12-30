/**
 * Texts of a book that are known here, but haven't arrived from another device yet: what is said
 * about them where they are missing, and before a book goes out without them. The desktop app
 * says the same (crates/ui/src/underway.rs).
 */
import { call } from './api';
import { confirm } from './ui/ask.svelte';
import { number } from './words';

/** So many are named. The others are counted. */
const NAMED = 5;

const name = (title: string) => (title ? `“${title}”` : 'a note without a title');

/** What stands in the book where such a text belongs. An empty page would look as if it was lost. */
export function gap(title: string): string {
  return `The text of ${name(title)} is still on its way from your other device.`;
}

export function question(titles: string[], action: string): { title: string; text: string; action: string } {
  if (titles.length === 1) {
    return {
      title: `${action} without the text of ${name(titles[0]!)}?`,
      text: 'It is still on its way from your other device. After the next sync it should be here.',
      action,
    };
  }
  const names = titles.slice(0, NAMED).map(name);
  const more = titles.length - names.length;
  const last = more ? `${number(more)} more` : names.pop();
  return {
    title: `${action} without the text of ${number(titles.length)} notes?`,
    text: `Still on their way from your other device: ${names.join(', ')} and ${last}. After the next sync they should be here.`,
    action,
  };
}

/** Whether a note or a book can go out: all of it is here, or the user wants it as it is. */
export async function agreed(id: string, action: string): Promise<boolean> {
  const titles = await call<string[]>('book.underway', { id });
  return !titles.length || confirm(question(titles, action));
}
