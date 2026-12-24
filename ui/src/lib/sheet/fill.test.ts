import { describe, expect, it } from 'vitest';
import { continueLine, type Mode } from './fill';

function fill(texts: string[], count: number, mode: Mode = 'auto'): string[] {
  const at = continueLine(texts.map((v) => ({ v })), 'row', mode);
  const places = Array.from({ length: Math.abs(count) }, (_, i) => (count > 0 ? texts.length + i : -1 - i));
  return places.map((place) => at(place)?.v ?? '');
}

describe('continuing cells', () => {
  it.each([
    [['5'], ['5', '5']],
    [['1', '2'], ['3', '4']],
    [['1', '3'], ['5', '7']],
    [['0.1', '0.2'], ['0.3', '0.4']],
    [['1.50', '1.75'], ['2.00', '2.25']],
    [['1,000', '2,000'], ['3,000', '4,000']],
    [['10%', '20%'], ['30%', '40%']],
    [['10', '8'], ['6', '4']],
    // Uneven numbers go on along the line through them.
    [['1', '2', '4'], ['5.33333333333', '6.83333333333']],
    [['2026-12-30'], ['2026-12-31', '2027-01-01']],
    [['2026-01-01', '2026-01-08'], ['2026-01-15', '2026-01-22']],
    [['2026-01-31', '2026-02-28'], ['2026-03-31', '2026-04-30']],
    [['2026-9-9'], ['2026-9-10', '2026-9-11']],
    [['30 Dec 1923'], ['31 Dec 1923', '1 Jan 1924']],
    [['December 31, 1923'], ['January 1, 1924', 'January 2, 1924']],
    [['Fri'], ['Sat', 'Sun', 'Mon']],
    [['monday'], ['tuesday', 'wednesday']],
    [['MON', 'WED'], ['FRI', 'SUN', 'TUE']],
    [['April', 'May'], ['June', 'July']],
    [['May'], ['Jun', 'Jul']],
    [['Nov'], ['Dec', 'Jan']],
    [['Thứ Bảy'], ['Chủ Nhật', 'Thứ Hai']],
    [['星期六'], ['星期日', '星期一']],
    [['Tháng 12'], ['Tháng 1', 'Tháng 2']],
    [['Chapter 1'], ['Chapter 2', 'Chapter 3']],
    [['Scene 09'], ['Scene 10', 'Scene 11']],
    [['第9章'], ['第10章', '第11章']],
    [['Chapter 1', 'Chapter 3'], ['Chapter 5', 'Chapter 7']],
    [['Mai', 'Lan'], ['Mai', 'Lan', 'Mai']],
    [['1', 'x'], ['2', 'x', '3', 'x']],
    [['Mon', '1', '2'], ['Tue', '3', '4', 'Wed', '5']],
    [['=A1*2', '=B$1'], ['=A3*2', '=B$1']],
    [['TRUE'], ['TRUE']],
  ])('%s', (texts, expected) => expect(fill(texts, expected.length)).toEqual(expected));

  it('goes backwards', () => {
    expect(fill(['5', '6'], -3)).toEqual(['4', '3', '2']);
    expect(fill(['Chapter 2'], -3)).toEqual(['Chapter 1', 'Chapter 0', 'Chapter 0']);
    expect(fill(['=A5'], -1)).toEqual(['=A4']);
  });

  it('copies or counts when asked to', () => {
    expect(fill(['1'], 2, 'flip')).toEqual(['2', '3']);
    expect(fill(['Mon'], 2, 'flip')).toEqual(['Mon', 'Mon']);
    expect(fill(['1', '2'], 3, 'copy')).toEqual(['1', '2', '1']);
  });

  it('keeps the look and shifts formulas sideways', () => {
    const at = continueLine([{ v: '=A1', bold: true }], 'col', 'auto');
    expect(at(2)).toEqual({ v: '=C1', bold: true });
  });
});
