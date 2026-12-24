/** Titles, icons and relations of the notes a map refers to, kept up to date. */
import { call } from '../../api';
import { library } from '../../state/library.svelte';
import type { Graph, GraphEdge, GraphNode } from '../../types';

export class Known {
  notes = $state.raw<ReadonlyMap<string, GraphNode>>(new Map());
  edges = $state.raw<GraphEdge[]>([]);
  /** The first answer is in, so a note that is missing really is. */
  ready = $state(false);
  #ids: string[] = [];
  #turn = 0;

  /** Follows these notes until the function it returns is called. */
  follow(ids: string[]): () => void {
    this.#ids = ids;
    void this.refresh();
    return library.onChange((changes) => {
      if (changes.everything || this.#ids.some((id) => changes.notes.includes(id))) void this.refresh();
    });
  }

  async refresh(): Promise<void> {
    const turn = ++this.#turn;
    const graph = this.#ids.length ? await call<Graph>('graph.of', { notes: this.#ids }).catch(() => null) : { nodes: [], edges: [] };
    // Only the last question counts. When it fails, what is shown stays.
    if (!graph || turn !== this.#turn) return;
    this.notes = new Map(graph.nodes.map((note) => [note.id, note]));
    this.edges = graph.edges;
    this.ready = true;
  }
}
