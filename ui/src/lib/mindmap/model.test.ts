import { describe, expect, it } from 'vitest';
import { change, count, find, insert, lighterSide, move, notesIn, parentOf, readMindmap, remove, renewed, trail, walk, withSides, writeMindmap, type Topic } from './model';

/** `a(b c(d))` as a tree whose ids are its texts. */
function tree(text: string, more: Record<string, Partial<Topic>> = {}): Topic {
  let at = 0;
  const read = (): Topic => {
    const name = /^\w+/.exec(text.slice(at))![0];
    at += name.length;
    const children: Topic[] = [];
    if (text[at] === '(') {
      at++;
      while (text[at] !== ')') {
        children.push(read());
        if (text[at] === ' ') at++;
      }
      at++;
    }
    return { id: name, text: name, children, ...more[name] };
  };
  return read();
}

function shape(from: Topic): string {
  return from.children.length ? `${from.id}(${from.children.map(shape).join(' ')})` : from.id;
}

const right = { side: 'right' as const };
const left = { side: 'left' as const };

describe('reading', () => {
  it('starts a new note with an empty root', () => {
    const root = readMindmap({});
    expect(root).toMatchObject({ text: '', children: [] });
    expect(root.id).not.toBe('');
  });

  it('survives damaged content', () => {
    const root = readMindmap({ root: { id: 'r', text: 7, children: [null, { id: 'r', text: 'twin', color: 9, folded: 'no', note: 3 }, 'x'] } } as never);
    expect(root.text).toBe('');
    expect(root.children).toHaveLength(3);
    expect(new Set([...walk(root)].map((t) => t.id)).size).toBe(4);
    expect(root.children[1]).toEqual({ id: root.children[1]!.id, text: 'twin', side: root.children[1]!.side, children: [] });
  });

  it('never opens with everything folded away', () => {
    expect(readMindmap({ root: { id: 'r', text: 'R', folded: true, children: [] } })).not.toHaveProperty('folded');
  });

  it('keeps what it does not know and lists the linked notes once', () => {
    const content = { type: 'mindmap', later: 1, root: { id: 'r', text: 'R', shape: 'cloud', children: [{ id: 'a', text: 'A', side: 'left', note: 'n1', children: [{ id: 'b', text: 'B', side: 'left', note: 'n1', children: [] }] }] } };
    const root = readMindmap(content);
    expect(find(root, 'b')).toEqual({ id: 'b', text: 'B', note: 'n1', children: [] });
    const out = writeMindmap(root, content);
    expect(out).toMatchObject({ type: 'mindmap', later: 1, notes: ['n1'], root: { shape: 'cloud' } });
    expect(JSON.parse(JSON.stringify(out))).toEqual(out);
  });
});

describe('finding', () => {
  const root = tree('r(a(b c) d)');
  it('knows the way down', () => {
    expect(trail(root, 'c').map((t) => t.id)).toEqual(['r', 'a', 'c']);
    expect(trail(root, 'x')).toEqual([]);
    expect(parentOf(root, 'd')?.id).toBe('r');
    expect(parentOf(root, 'r')).toBeUndefined();
    expect(count(root)).toBe(4);
  });
});

describe('editing', () => {
  it('shares what it leaves alone', () => {
    const root = tree('r(a(b) c)');
    const next = change(root, 'b', (t) => ({ ...t, text: 'B' }));
    expect(find(next, 'b')?.text).toBe('B');
    expect(find(root, 'b')?.text).toBe('b');
    expect(next.children[1]).toBe(root.children[1]);
    expect(change(root, 'missing', (t) => ({ ...t }))).toBe(root);
  });

  it('inserts in front of a topic or last, and unfolds the parent', () => {
    const root = tree('r(a(b c))', { a: { ...right, folded: true } });
    expect(shape(insert(root, { parent: 'a', before: 'c' }, [tree('x')]))).toBe('r(a(b x c))');
    const next = insert(root, { parent: 'a', before: null }, [tree('x', { x: left })]);
    expect(shape(next)).toBe('r(a(b c x))');
    expect(find(next, 'a')?.folded).toBeUndefined();
    expect(find(next, 'x')).not.toHaveProperty('side');
  });

  it('moves a branch, but never into itself', () => {
    const root = tree('r(a(b) c)', { a: right, c: left });
    expect(shape(move(root, 'a', { parent: 'c', before: null }))).toBe('r(c(a(b)))');
    expect(find(move(root, 'a', { parent: 'c', before: null }), 'a')).not.toHaveProperty('side');
    expect(find(move(root, 'b', { parent: 'r', before: 'c', side: 'left' }), 'b')?.side).toBe('left');
    expect(move(root, 'a', { parent: 'b', before: null })).toBe(root);
    expect(move(root, 'r', { parent: 'a', before: null })).toBe(root);
  });

  it('removes a branch but not the root', () => {
    const root = tree('r(a(b) c)');
    expect(shape(remove(root, 'a'))).toBe('r(c)');
    expect(remove(root, 'r')).toBe(root);
  });

  it('copies with new ids', () => {
    const copy = renewed(tree('a(b)', { a: left, b: { color: 2 } }));
    expect(copy).toMatchObject({ text: 'a', children: [{ text: 'b', color: 2 }] });
    expect([copy.id, copy.children[0]!.id]).not.toContain('a');
    expect(copy).not.toHaveProperty('side');
  });

  it('collects the notes in use', () => {
    expect(notesIn(tree('r(a b(c))', { a: { note: 'x' }, b: { note: 'y' }, c: { note: 'x' } }))).toEqual(['x', 'y']);
  });
});

describe('sides', () => {
  it('sends the next main topic to the lighter side', () => {
    expect(lighterSide(tree('r'))).toBe('right');
    expect(lighterSide(tree('r(a)', { a: right }))).toBe('left');
    expect(lighterSide(tree('r(a b(c d))', { a: right, b: left }))).toBe('right');
    expect(find(insert(tree('r(a)', { a: right }), { parent: 'r', before: null }, [tree('b')]), 'b')?.side).toBe('left');
  });

  it('shares out many at once by their weight', () => {
    const sides = (root: Topic) => withSides(root).children.map((t) => t.side![0]).join('');
    expect(sides(tree('r(a b c d)'))).toBe('rrll');
    expect(sides(tree('r(a(x y z) b c d)'))).toBe('rlll');
    expect(sides(tree('r(a)'))).toBe('r');
  });

  it('keeps the sides that were chosen', () => {
    const root = tree('r(a b)', { a: left, b: left });
    expect(withSides(root)).toBe(root);
  });
});
