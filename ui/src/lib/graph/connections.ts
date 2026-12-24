/** The connections of each note in a graph, in words. */
import type { Graph, GraphEdge, GraphNode } from '../types';
import { nameOf } from './board/names';

export interface Connection {
  key: string;
  kind: GraphEdge['kind'];
  label: string;
  /** It starts at this note. For the tree: this note holds the other. */
  outgoing: boolean;
  other: GraphNode;
}

const ORDER: GraphEdge['kind'][] = ['relation', 'link', 'inside'];

/** What every note is connected to, relations first. */
export function connections(graph: Pick<Graph, 'nodes' | 'edges'>): Map<string, Connection[]> {
  const nodes = new Map(graph.nodes.map((node) => [node.id, node]));
  const out = new Map<string, Connection[]>(graph.nodes.map((node) => [node.id, []]));
  for (const { id, from, to, kind, label } of graph.edges.toSorted((a, b) => ORDER.indexOf(a.kind) - ORDER.indexOf(b.kind))) {
    const [start, end] = [nodes.get(from), nodes.get(to)];
    if (!start || !end) continue;
    const key = id ?? `${kind} ${from} ${to}`;
    out.get(from)!.push({ key, kind, label, outgoing: true, other: end });
    out.get(to)!.push({ key, kind, label, outgoing: false, other: start });
  }
  return out;
}

/**
 * The words before and after the other note's name, as in the links panel:
 * `travels with Tuấn`, `Tuấn owes money to`.
 */
export function wording({ kind, label, outgoing }: Pick<Connection, 'kind' | 'label' | 'outgoing'>): { before?: string; after?: string } {
  if (kind === 'link') return { before: outgoing ? 'links to' : 'linked from' };
  if (kind === 'inside') return { before: outgoing ? 'holds' : 'inside' };
  return outgoing ? { before: label || 'related to' } : { after: label || 'is related to this' };
}

export function sentence(connection: Connection): string {
  const { before, after } = wording(connection);
  return [before, nameOf(connection.other), after].filter(Boolean).join(' ');
}
