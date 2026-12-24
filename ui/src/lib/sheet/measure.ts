/** Widths of texts in the type of the grid. */
import { fonts, ruler } from '../graph/board/type.svelte';
import type { Measure } from './line';

/** 13 pixels, the size `--t-2` has. */
const SIZE = 13;
const MOST = 20_000;

let loaded = -1;
let rulers: { plain: (text: string) => number; bold: (text: string) => number };
const known = { plain: new Map<string, number>(), bold: new Map<string, number>() };

/** Read inside a derived value, it asks for new measures once a font has arrived. */
export function textMeasure(): Measure {
  if (loaded !== fonts.loaded) {
    loaded = fonts.loaded;
    rulers = { plain: ruler(400, SIZE), bold: ruler(640, SIZE) };
    known.plain.clear();
    known.bold.clear();
  }
  return (text, bold) => {
    const weight = bold ? 'bold' : 'plain';
    const widths = known[weight];
    let width = widths.get(text);
    if (width === undefined) {
      if (widths.size > MOST) widths.clear();
      width = rulers[weight](text);
      widths.set(text, width);
    }
    return width;
  };
}
