import { describe, expect, it } from 'vitest';
import type { GraphEdge, GraphNode } from '../types';
import { connections, sentence } from './connections';

const node = (id: string, more: Partial<GraphNode> = {}): GraphNode => ({ id, title: id, kind: 'text', color: null, icon: null, cover: null, words: 0, locked: false, depth: 0, ...more });
const edge = (kind: GraphEdge['kind'], from: string, to: string, label = ''): GraphEdge => ({ id: kind === 'relation' ? `${from}${to}${label}` : null, from, to, kind, label });

const graph = {
  nodes: [node('Mai'), node('Jo'), node('Book', { kind: 'book' }), node('x', { title: '', locked: true })],
  edges: [edge('inside', 'Book', 'Mai'), edge('link', 'Jo', 'Mai'), edge('relation', 'Mai', 'Jo', 'sister of'), edge('relation', 'Mai', 'x'), edge('link', 'Mai', 'gone')],
};

describe('connections', () => {
  const seen = connections(graph);

  it('reads from both ends, relations first', () => {
    expect(seen.get('Mai')!.map(sentence)).toEqual(['sister of Jo', 'related to Protected note', 'linked from Jo', 'inside Book']);
    expect(seen.get('Jo')!.map(sentence)).toEqual(['Mai sister of', 'links to Mai']);
    expect(seen.get('Book')!.map(sentence)).toEqual(['holds Mai']);
  });

  it('gives every connection of a note its own key', () => {
    for (const list of seen.values()) expect(new Set(list.map((one) => one.key)).size).toBe(list.length);
  });
});
