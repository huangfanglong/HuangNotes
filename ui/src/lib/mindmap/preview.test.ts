import { describe, expect, it } from 'vitest';
import { mindmapPreview } from './preview';

const map = (root: object) => mindmapPreview({ type: 'mindmap', root });

/** Every tag is closed in the right order, attributes are quoted. */
function wellFormed(svg: string): boolean {
  const open: string[] = [];
  const rest = svg.replace(/<(\/?)([\w:]+)((?:\s[\w:-]+="[^"<]*")*)(\/?)>/g, (_, end: string, name: string, __, single: string) => {
    if (end) return open.pop() === name ? '' : '<';
    if (!single) open.push(name);
    return '';
  });
  return !open.length && !/[<>]/.test(rest);
}

describe('mindmapPreview', () => {
  it('draws an empty map', () => {
    const svg = mindmapPreview({});
    expect(svg).toMatch(/^<svg xmlns="http:\/\/www.w3.org\/2000\/svg"/);
    expect(wellFormed(svg)).toBe(true);
  });

  it('shows every topic and a branch to each', () => {
    const svg = map({ id: 'r', text: 'Novel', children: [{ id: 'a', text: 'Mai Trần', side: 'left', color: 2, note: 'n', children: [{ id: 'b', text: '船长', children: [] }] }] });
    for (const text of ['Novel', 'Mai Trần', '船长']) expect(svg).toContain(`>${text}<`);
    expect(svg.match(/<path d="M-?[\d.]+ -?[\d.]+C/g)).toHaveLength(2);
    expect(wellFormed(svg)).toBe(true);
  });

  it('needs nothing from the page', () => {
    const svg = map({ id: 'r', text: 'Novel', children: [{ id: 'a', text: 'a', color: 1, children: [] }] });
    expect(svg).not.toMatch(/var\(|class=|style=|#[0-9a-f]{3}/i);
  });

  it('breaks long topics into lines', () => {
    const svg = map({ id: 'r', text: 'She had promised herself never to go back to the harbour after dark', children: [] });
    expect(svg.match(/<tspan /g)!.length).toBeGreaterThan(1);
  });

  it('says how many topics are folded away', () => {
    const svg = map({ id: 'r', text: 'R', children: [{ id: 'a', text: 'A', folded: true, children: [{ id: 'b', text: 'hidden', children: [] }] }] });
    expect(svg).toContain('>+1<');
    expect(svg).not.toContain('hidden');
  });

  it('escapes what a topic says', () => {
    const svg = map({ id: 'r', text: '</text><script>alert("1")</script>&\u0000\uD800', children: [] });
    expect(svg).not.toContain('<script');
    expect(svg).toContain('&amp;');
    expect(svg).not.toMatch(/[\u0000\uD800]/);
    expect(wellFormed(svg)).toBe(true);
  });
});
