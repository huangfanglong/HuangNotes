import { describe, expect, it, vi } from 'vitest';
import type { GraphEdge, GraphNode } from '../types';
import type { Dot, Line } from './force';
import { letter, type Request } from './lettering';

vi.mock('../icons', () => ({ noteIcon: () => null }));

const dot = (id: string, x: number, y: number, depth: number, title = id): Dot => ({ id, x, y, radius: 8, note: { id, title, kind: 'text', color: null, icon: null, cover: null, words: 0, locked: false, depth } satisfies GraphNode });
const line = (source: Dot, target: Dot, kind: GraphEdge['kind'] = 'relation', label = 'sister of', step = 0): Line => ({ source, target, step, edge: { id: null, from: source.id, to: target.id, kind, label } });

const [mai, jo, han, far] = [dot('Mai', 0, 0, 0), dot('Jo', 180, 0, 1), dot('Han', 90, 34, 1, 'Old Han'), dot('Tuấn', 180, 160, 2)];
const request: Request = {
  dots: [mai, jo, han, far],
  lines: [line(mai, jo), line(jo, far, 'relation', 'travels with'), line(mai, han, 'link', '')],
  k: 1,
  over: null,
  near: new Set(),
  selected: null,
  fit: (_, text, most) => (text.length * 7 <= most ? { text, width: text.length * 7 } : { text: `${text.slice(0, most / 7 - 1)}…`, width: most }),
  text: 13,
  small: 12,
};
const names = (more: Partial<Request> = {}) => letter({ ...request, ...more }).names.map((name) => name.dot.id);

describe('letter', () => {
  it('names the middle first and labels relations along their lines', () => {
    const { names, labels, ways } = letter(request);
    expect(names[0]!.dot).toBe(mai);
    expect(labels.map((label) => label.text)).toEqual(['sister of', 'travels with']);
    expect(labels[0]!.at.angle).toBeCloseTo(0);
    expect(Math.abs(labels[1]!.at.angle)).toBeCloseTo(Math.PI / 2);
    expect(ways).toHaveLength(3);
  });

  it('gives a label the place that a name could also want', () => {
    // Below Han there is room, above runs the line from Mai to Jo with its label.
    const han = letter(request).names.find((name) => name.dot.id === 'Han')!;
    expect(han.at.y).toBeGreaterThan(34);
  });

  it('cuts a name short rather than leaving it out', () => {
    // Others stand above, below and on the left, and on the right not far away.
    const long = dot('long', 0, 300, 1, 'The missing page of the log');
    const crowd = [dot('a', 0, 280, 1, ''), dot('b', 0, 320, 1, ''), dot('c', -22, 300, 1, ''), dot('d', 110, 300, 1, '')];
    const found = letter({ ...request, dots: [mai, long, ...crowd], lines: [] }).names.find((name) => name.dot === long);
    expect(found?.text).toMatch(/^The .*…$/);
  });

  it('names only what is near while everything is small, and always what is asked for', () => {
    expect(names({ k: 0.6 })).not.toContain('Tuấn');
    expect(names({ k: 0.3 })).toEqual(['Mai']);
    expect(names({ k: 0.3, selected: 'Tuấn' })).toContain('Tuấn');
    expect(names({ k: 0.3, over: 'Jo', near: new Set(['Jo', 'Mai', 'Tuấn']) })).toEqual(expect.arrayContaining(['Jo', 'Mai']));
  });
});
