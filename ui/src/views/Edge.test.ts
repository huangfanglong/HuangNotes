import { describe, expect, it } from 'vitest';
import type { OutlineRow } from '../lib/types';
import { divide } from './Edge.svelte';

const row = (words: number) => ({ id: String(words), words }) as OutlineRow;

describe('divide', () => {
  it('gives chapters room by their length', () => {
    const { blocks, pages, rest } = divide([row(2500), row(7500)], 0);
    expect(blocks.map((b) => Math.round(b.share))).toEqual([25, 75]);
    expect([pages, rest]).toEqual([40, 0]);
  });
  it('shows an empty chapter as a page', () => {
    expect(divide([row(0), row(250)], 0).blocks.map((b) => b.share)).toEqual([50, 50]);
  });
  it('leaves room up to the goal', () => {
    const { blocks, rest } = divide([row(5000)], 20_000);
    expect([blocks[0]!.share, rest]).toEqual([25, 75]);
    expect(divide([row(30_000)], 20_000).rest).toBe(0);
  });
});
