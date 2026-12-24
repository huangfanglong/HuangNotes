import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { DocNode, GraphEdge } from '../types';
import { RelationMap } from './relationmap.svelte';

/** A library that knows notes and relations. */
const core = vi.hoisted(() => ({ relations: new Map<string, { from: string; to: string; label: string }>(), next: 1 }));

vi.mock('../api', () => ({
  call: async (command: string, args: Record<string, string> & { notes: string[] }) => {
    const { relations } = core;
    if (command === 'relation.add') {
      const id = `rel${core.next++}`;
      relations.set(id, { from: args.from!, to: args.to!, label: args.label! });
      return id;
    }
    if (command === 'relation.remove' || command === 'relation.rename') {
      const found = relations.get(args.id!);
      if (!found) throw new Error('That relation no longer exists.');
      if (command === 'relation.remove') relations.delete(args.id!);
      else found.label = args.label!;
      return null;
    }
    const edges = [...relations].filter(([, r]) => args.notes.includes(r.from) && args.notes.includes(r.to));
    return { nodes: args.notes.map((id) => ({ id })), edges: edges.map(([id, r]) => ({ id, kind: 'relation', ...r })), more: false };
  },
}));

const stored = (): DocNode => ({ type: 'map', places: [{ note: 'mai', x: 0, y: 0 }, { note: 'jo', x: 300, y: 0 }], texts: [{ id: 't', x: 0, y: 200, text: 'Harbour' }], notes: ['mai', 'jo'] });

function open(content = stored()) {
  const changed = vi.fn();
  const map = new RelationMap(content, changed);
  map.known.follow(['mai', 'jo']);
  return { map, changed };
}

const said = (map: RelationMap) => map.relations.map(({ from, label, to }: GraphEdge) => `${from} ${label} ${to}`);

beforeEach(() => {
  core.relations.clear();
  core.next = 1;
});

describe('cards and texts', () => {
  it('adds notes where there is room, each only once', () => {
    const { map } = open();
    expect(map.add(['han', 'jo', 'han'], { x: 0, y: 0 }, [{ x: -84, y: -30, width: 168, height: 60 }])).toEqual(['han']);
    expect(map.plan.places).toHaveLength(3);
    expect(map.plan.places[2]).not.toMatchObject({ x: 0, y: 0 });
    expect(map.content().notes).toEqual(['mai', 'jo', 'han']);
    expect([...map.picked]).toEqual(['han']);
    expect(map.add(['jo'], { x: 0, y: 0 }, [])).toEqual([]);
    expect([...map.picked]).toEqual(['jo']);
  });

  it('moves the selection, and arrow keys in a row are one step', () => {
    const { map } = open();
    map.pick(['mai', 't']);
    map.move({ x: 10, y: 5 });
    for (let i = 0; i < 4; i++) map.nudge({ x: 8, y: 0 });
    expect(map.plan.places[0]).toMatchObject({ x: 42, y: 5 });
    expect(map.plan.texts[0]).toMatchObject({ x: 42, y: 205 });
    void map.undo.undo();
    expect(map.plan.places[0]).toMatchObject({ x: 10, y: 5 });
    void map.undo.undo();
    expect(map.content()).toEqual(stored());
    void map.undo.redo();
    void map.undo.redo();
    expect(map.plan.places[0]).toMatchObject({ x: 42, y: 5 });
  });

  it('takes cards off and says how many', () => {
    const { map, changed } = open();
    map.pick(['mai', 't']);
    expect(map.remove()).toBe(1);
    expect(map.content()).toMatchObject({ notes: ['jo'], texts: [] });
    expect(changed).toHaveBeenCalledTimes(1);
    void map.undo.undo();
    expect(map.content()).toEqual(stored());
    expect([...map.picked]).toEqual(['mai', 't']);
  });

  it('writes texts and drops empty ones', () => {
    const { map } = open();
    map.addText({ x: 1, y: 1 });
    map.finishText();
    expect(map.undo.canUndo).toBe(false);
    map.addText({ x: 1.4, y: 1 });
    map.write('The island ');
    expect(map.content().texts).toHaveLength(2);
    map.finishText();
    expect(map.plan.texts[1]).toMatchObject({ text: 'The island', x: 1, y: 1 });
    expect(map.picked.size).toBe(1);
    map.editText(map.plan.texts[1]!.id);
    expect(map.finishText()).toBe(false);
    map.editText('t');
    map.write('');
    map.finishText();
    expect(map.plan.texts.map((one) => one.text)).toEqual(['The island']);
    void map.undo.undo();
    void map.undo.undo();
    expect(map.content()).toEqual(stored());
  });

  it('gives back an abandoned text with redo', () => {
    const { map } = open();
    map.editText('t');
    map.write('Something long');
    map.cancelText();
    expect(map.content()).toEqual(stored());
    void map.undo.redo();
    expect(map.plan.texts[0]!.text).toBe('Something long');
  });

  it('begins a new step for the arrow keys after an undo', () => {
    const { map } = open();
    map.pick(['mai']);
    map.move({ x: 100, y: 0 });
    map.nudge({ x: 8, y: 0 });
    void map.undo.undo();
    map.nudge({ x: 0, y: 8 });
    void map.undo.undo();
    expect(map.plan.places[0]).toMatchObject({ x: 100, y: 0 });
    void map.undo.undo();
    expect(map.content()).toEqual(stored());
  });

  it('keeps the selection when another device changed the map', () => {
    const { map, changed } = open();
    map.pick(['mai', 'jo']);
    map.move({ x: 5, y: 0 });
    changed.mockClear();
    map.read({ type: 'map', places: [{ note: 'jo', x: 0, y: 0 }], texts: [], notes: ['jo'] });
    expect([...map.picked]).toEqual(['jo']);
    expect([map.undo.canUndo, changed.mock.calls.length]).toEqual([false, 0]);
  });
});

describe('relations', () => {
  it('are added in the library and can be taken back again and again', async () => {
    const { map, changed } = open();
    await map.relate({ from: 'mai', to: 'jo', label: 'sister of' });
    expect(said(map)).toEqual(['mai sister of jo']);
    expect(map.relation).toBe('rel1');
    for (let i = 0; i < 2; i++) {
      await map.undo.undo();
      expect(said(map)).toEqual([]);
      await map.undo.redo();
      expect(said(map)).toEqual(['mai sister of jo']);
    }
    expect(changed).not.toHaveBeenCalled();
  });

  it('follow a relation whose id changed on the way', async () => {
    const { map } = open();
    await map.relate({ from: 'mai', to: 'jo', label: 'sister of' });
    await map.rename(map.relations[0]!, 'twin of');
    await map.unrelate(map.relations[0]!);
    expect(said(map)).toEqual([]);
    await map.undo.undo();
    expect(said(map)).toEqual(['mai twin of jo']);
    await map.undo.undo();
    expect(said(map)).toEqual(['mai sister of jo']);
    await map.undo.undo();
    expect(said(map)).toEqual([]);
    await map.undo.redo();
    await map.undo.redo();
    expect(said(map)).toEqual(['mai twin of jo']);
    await map.undo.redo();
    expect(said(map)).toEqual([]);
  });

  it('turn around and back', async () => {
    const { map } = open();
    await map.relate({ from: 'mai', to: 'jo', label: 'teaches' });
    await map.turn(map.relations[0]!);
    expect(said(map)).toEqual(['jo teaches mai']);
    expect(map.relation).toBe(map.relations[0]!.id);
    await map.undo.undo();
    expect(said(map)).toEqual(['mai teaches jo']);
    await map.undo.undo();
    expect(said(map)).toEqual([]);
  });
});
