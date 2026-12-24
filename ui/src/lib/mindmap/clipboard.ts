/** The branch copied last. As text it would lose colours, links and line breaks. */
import type { Topic } from './model';
import { fromOutline, toOutline } from './outline';

export const clipboard = {
  topics: [] as Topic[],
  text: '',

  /** Remembers a branch and returns it as text for other programs. */
  keep(topic: Topic): string {
    this.topics = [topic];
    this.text = toOutline(topic);
    return this.text;
  },
};

/** Windows changes line ends on the way through its clipboard. */
const plain = (text: string) => text.replace(/\r\n?/g, '\n').trimEnd();

/** The copied branch if this is its text, or what the text says. */
export function topicsFrom(text: string): Topic[] {
  return clipboard.text && plain(text) === plain(clipboard.text) ? clipboard.topics : fromOutline(text);
}
