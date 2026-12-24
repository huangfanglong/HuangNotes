import { describe, expect, it, vi } from 'vitest';
import type { DocNode } from '../types';
import { Mindmap } from './mindmap.svelte';
import type { Topic } from './model';
import { fromOutline } from './outline';

/** The map as an outline. A star marks the selected topic, a plus a folded one. */
function look(map: Mindmap): string {
  const line = (one: Topic, depth: number): string[] => [
    '  '.repeat(depth) + one.text + (one.folded ? '+' : '') + (one.id === map.selected ? '*' : ''),
    ...one.children.flatMap((child) => line(child, depth + 1)),
  ];
  return line(map.root, 0).join('\n');
}

const stored = (): DocNode => ({
  type: 'mindmap',
  root: {
    id: 'r',
    text: 'Book',
    children: [
      { id: 'a', text: 'People', side: 'right', children: [{ id: 'a1', text: 'Mai', children: [] }, { id: 'a2', text: 'Jo', children: [] }] },
      { id: 'b', text: 'Places', side: 'right', children: [] },
      { id: 'c', text: 'Time', side: 'left', children: [] },
    ],
  },
  notes: [],
});

function open(content = stored()) {
  const changed = vi.fn();
  const map = new Mindmap(content, changed);
  return { map, changed };
}

describe('writing', () => {
  it('adds a topic after the selected one, and one undo takes it back with its text', () => {
    const { map } = open();
    map.select('a1');
    map.add('after');
    expect(map.draft).toBe('');
    map.write('Hoa ');
    map.commit();
    expect(look(map)).toBe('Book\n  People\n    Mai\n    Hoa*\n    Jo\n  Places\n  Time');
    void map.undo.undo();
    expect(look(map)).toBe('Book\n  People\n    Mai*\n    Jo\n  Places\n  Time');
    void map.undo.redo();
    expect(map.topic.text).toBe('Hoa');
  });

  it('takes back a new topic that stays empty', () => {
    const { map } = open();
    map.select('b');
    map.add('inside');
    map.commit();
    expect([map.selected, map.undo.canUndo, map.undo.canRedo]).toEqual(['b', false, false]);
    expect(map.topic.children).toEqual([]);
  });

  it('keeps the side of the topic it is added to', () => {
    const { map } = open();
    map.select('c');
    map.add('after');
    map.write('Weather');
    map.commit();
    expect(map.topic.side).toBe('left');
    map.select('r');
    map.add('after');
    expect(map.topic.side).toBe('left');
  });

  it('stores the text while it is still being written', () => {
    const { map, changed } = open();
    map.select('a1');
    map.edit('');
    map.write('船长');
    expect(changed).toHaveBeenCalledTimes(1);
    expect(JSON.stringify(map.content())).toContain('船长');
    expect(map.topic.text).toBe('Mai');
  });

  it('gives back an abandoned text with redo', () => {
    const { map } = open();
    map.select('a1');
    map.edit('');
    map.write('Something long');
    map.cancel();
    expect(map.topic.text).toBe('Mai');
    void map.undo.redo();
    expect(map.topic.text).toBe('Something long');
  });

  it('is no change when the text is the same', () => {
    const { map } = open();
    map.select('a1');
    map.edit();
    map.commit();
    map.edit();
    map.cancel();
    expect(map.undo.canUndo).toBe(false);
  });

  it('keeps what was written when another topic is selected', () => {
    const { map } = open();
    map.select('a1');
    map.edit('');
    map.write('Mai Trần');
    map.select('b');
    expect(look(map)).toContain('Mai Trần\n');
    expect(map.selected).toBe('b');
  });
});

describe('changing the tree', () => {
  it('selects a neighbour after removing a topic', () => {
    const { map } = open();
    map.select('a1');
    map.remove();
    expect(map.selected).toBe('a2');
    map.remove();
    expect(map.selected).toBe('a');
    map.select('r');
    map.remove();
    expect(look(map)).toBe('Book*\n  People\n  Places\n  Time');
  });

  it('folds, and selects what stays in sight', () => {
    const { map } = open();
    map.select('a2');
    map.fold('a');
    expect(look(map)).toContain('People+*');
    expect(map.undo.canUndo).toBe(false);
    map.fold();
    expect(look(map)).toContain('People*');
    map.select('b');
    map.fold();
    expect(map.topic.folded).toBeUndefined();
  });

  it('moves a topic with Alt and the arrows', () => {
    const { map } = open();
    map.select('a2');
    map.shift('up');
    expect(look(map)).toContain('    Jo*\n    Mai');
    map.shift('up');
    map.shift('down');
    expect(look(map)).toContain('    Mai\n    Jo*');
    map.shift('right');
    expect(look(map)).toContain('    Mai\n      Jo*');
    map.shift('left');
    map.shift('left');
    expect(look(map)).toContain('  People\n    Mai\n  Jo*\n  Places');
    expect(map.topic.side).toBe('right');
    map.shift('left');
    expect(map.topic.side).toBe('left');
    for (let i = 0; i < 6; i++) void map.undo.undo();
    expect(map.content()).toEqual(stored());
  });

  it('links a note and lists it', () => {
    const { map } = open();
    map.select('b');
    map.link('n1', 'Harbour');
    map.select('c');
    map.add('inside');
    map.write('x');
    map.commit();
    map.link('n2');
    expect(map.content().notes).toEqual(['n1', 'n2']);
    map.link(undefined);
    expect(map.content().notes).toEqual(['n1']);
  });

  it('colours a topic once', () => {
    const { map } = open();
    map.select('b');
    map.colour(2);
    map.colour(2);
    void map.undo.undo();
    expect([map.topic.color, map.undo.canUndo]).toEqual([undefined, false]);
  });
});

describe('pasting', () => {
  it('puts an outline inside the selected topic', () => {
    const { map } = open();
    map.select('b');
    map.paste(fromOutline('Harbour\n\tPier\nIsland'));
    expect(look(map)).toContain('  Places\n    Harbour*\n      Pier\n    Island\n');
  });

  it('starts an empty map from a single branch', () => {
    const { map } = open({});
    map.paste(fromOutline('Book\n\tPeople\n\tPlaces\n\tTime\n\tThings'));
    expect(look(map)).toBe('Book*\n  People\n  Places\n  Time\n  Things');
    expect(map.root.children.map((t) => t.side)).toEqual(['right', 'right', 'left', 'left']);
  });
});

describe('content from another device', () => {
  const other = (): DocNode => ({ type: 'mindmap', root: { id: 'r', text: 'Novel', children: [{ id: 'a', text: 'People', side: 'right', children: [{ id: 'a1', text: 'Mai Trần', children: [] }] }] }, notes: [] });

  it('keeps the selection, or the nearest topic above it', () => {
    const { map, changed } = open();
    map.select('a1');
    map.read(other());
    expect(map.selected).toBe('a1');
    const second = open().map;
    second.select('a2');
    second.read(other());
    expect(second.selected).toBe('a');
    expect(changed).not.toHaveBeenCalled();
  });

  it('goes on writing in a topic that is still there', () => {
    const { map } = open();
    map.select('a1');
    map.edit();
    map.read(other());
    expect(map.draft).toBe('Mai Trần');
    map.select('a');
    map.edit();
    map.select('a');
    map.read({ root: { id: 'r', text: 'Novel', children: [] } });
    expect([map.draft, map.selected]).toEqual([null, 'r']);
  });

  it('can not be undone', () => {
    const { map } = open();
    map.select('b');
    map.remove();
    map.read(other());
    expect(map.undo.canUndo).toBe(false);
  });
});
