import { describe, expect, it } from 'vitest';
import type { Topic } from './model';
import { fromOutline, toOutline } from './outline';

type Plain = string | [string, ...Plain[]];
const plain = (from: Topic): Plain => (from.children.length ? [from.text, ...from.children.map(plain)] : from.text);
const read = (text: string) => fromOutline(text).map(plain);

describe('an indented outline', () => {
  it('comes back the way it went out', () => {
    const text = 'Harbour\n\tThe pilot\n\t\tMai Trần\n\tThe fog\nThe island';
    const topics = fromOutline(text);
    expect(topics.map((t) => toOutline(t)).join('\n')).toBe(text);
    expect(topics.map(plain)).toEqual([['Harbour', ['The pilot', 'Mai Trần'], 'The fog'], 'The island']);
  });

  it('puts a topic of several lines on one', () => {
    expect(toOutline({ id: 'a', text: 'one\n  two', children: [] })).toBe('one two');
  });

  it('reads spaces, tabs and uneven steps', () => {
    expect(read('a\n  b\n     c\n  d\n\te')).toEqual([['a', ['b', 'c'], ['d', 'e']]]);
    expect(read('    a\n  b\nc')).toEqual(['a', 'b', 'c']);
  });

  it('drops bullets, numbers and boxes', () => {
    expect(read('- a\n  * b\n  2. c\n  - [x] d\n• 章')).toEqual([['a', 'b', 'c', 'd'], '章']);
    expect(read('-5 degrees\n3.14')).toEqual(['-5 degrees', '3.14']);
  });

  it('puts text under the Markdown heading above it', () => {
    expect(read('# Book\n## One\n- rain\n  - fog\n## Two\ntext')).toEqual([['Book', ['One', ['rain', 'fog']], ['Two', 'text']]]);
  });

  it('skips empty lines and takes any line ending', () => {
    expect(read('a\r\n\r\n\tb\r\tc\n   \n')).toEqual([['a', 'b', 'c']]);
    expect(read(' \n')).toEqual([]);
  });
});
