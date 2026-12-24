import { describe, expect, it } from 'vitest';
import { cellName, parseCell } from './address';
import { Calculator, readFormula, type Change } from './calculator';
import { toSerial } from './dates';
import { isFormula } from './formula';
import { CellError, Day, readLiteral, toText } from './values';

const change = (name: string, text: string): Change => ({
  ...parseCell(name)!,
  input: isFormula(text) ? readFormula(text) : readLiteral(text),
});

function start(cells: Record<string, string>) {
  const calculator = new Calculator(20_000, 26, toSerial(2026, 12, 24));
  calculator.load(Object.entries(cells).map(([name, text]) => change(name, text)));
  return {
    calculator,
    set: (cells: Record<string, string>) => calculator.update(Object.entries(cells).map(([name, text]) => change(name, text))),
    get: (name: string) => {
      const { row, col } = parseCell(name)!;
      const value = calculator.value(row, col);
      return value instanceof CellError ? value.code : value instanceof Day ? toText(value) : value;
    },
  };
}

describe('recalculation', () => {
  it('follows changes through cells and ranges', () => {
    const { set, get } = start({ A1: '1', A2: '2', B1: '=SUM(A1:A3)', C1: '=B1*2', D1: '=COUNT(A:A)' });
    expect([get('B1'), get('C1'), get('D1')]).toEqual([3, 6, 2]);
    set({ A3: '4' });
    expect([get('B1'), get('C1'), get('D1')]).toEqual([7, 14, 3]);
    set({ A1: '', B1: '=A2' });
    expect([get('B1'), get('C1'), get('D1')]).toEqual([2, 4, 2]);
    // B1 no longer reads A3.
    set({ A3: '100' });
    expect(get('C1')).toBe(4);
  });

  it('works out only what depends on the change', () => {
    const { calculator, set } = start({ A1: '1', B1: '=A1+1', C1: '=B1+1', A2: '5', B2: '=A2', C2: '=SUM(A2:B2)' });
    const read: string[] = [];
    const value = calculator.value.bind(calculator);
    calculator.value = (row, col) => (read.push(cellName(row, col)), value(row, col));
    set({ A1: '2' });
    expect(read).not.toContain('A2');
    expect(read).toContain('B1');
    // The same result again stops there.
    read.length = 0;
    set({ A1: '=1+1' });
    expect(read).not.toContain('B1');
  });

  it('does each formula after what it reads', () => {
    // A diamond in which a wrong order would show an old value.
    const { set, get } = start({ A1: '1', B1: '=A1', C1: '=B1', D1: '=C1', E1: '=A1+D1' });
    set({ A1: '10' });
    expect(get('E1')).toBe(20);
  });

  it('follows a chain of 10,000 cells in any order', () => {
    const count = 10_000;
    const cells: Record<string, string> = {};
    for (let row = count; row > 1; row--) cells[`A${row}`] = `=A${row - 1}+1`;
    const { set, get } = start({ ...cells, A1: '1' });
    expect(get(`A${count}`)).toBe(count);
    set({ A1: '101' });
    expect(get(`A${count}`)).toBe(count + 100);
    // The chain closes into a circle and opens again.
    set({ A1: `=A${count}` });
    expect(get('A5000')).toBe('#CYCLE!');
    set({ A1: '0' });
    expect(get(`A${count}`)).toBe(count - 1);
  });

  it('keeps running totals of a long column', () => {
    const cells: Record<string, string> = {};
    for (let row = 1; row <= 3000; row++) {
      cells[`A${row}`] = '1';
      cells[`B${row}`] = `=SUM(A$1:A${row})`;
    }
    const { set, get } = start(cells);
    set({ A1: '11' });
    expect(get('B3000')).toBe(3010);
  });

  it('moves TODAY on with the date', () => {
    const { calculator, get } = start({ A1: '=TODAY()', B1: '=A1+1', C1: '=1' });
    expect(calculator.setToday(calculator.today)).toBe(false);
    expect(calculator.setToday(toSerial(2027, 1, 1))).toBe(true);
    expect([get('A1'), get('B1')]).toEqual(['2027-01-01', '2027-01-02']);
  });
});

describe('circles', () => {
  it('marks the cells of a circle and what reads them', () => {
    const { set, get } = start({ A1: '=B1', B1: '=C1+1', C1: '=A1', D1: '=A1+1', E1: '=IFERROR(A1,"caught")', F1: '=F1', G1: '=COUNT(A1:C1)' });
    expect(['A1', 'B1', 'C1', 'D1', 'E1', 'F1', 'G1'].map(get)).toEqual(['#CYCLE!', '#CYCLE!', '#CYCLE!', '#CYCLE!', 'caught', '#CYCLE!', 0]);
    set({ C1: '5' });
    expect(['A1', 'B1', 'C1', 'D1', 'E1', 'G1'].map(get)).toEqual([6, 6, 5, 7, 6, 3]);
  });

  it('finds circles through ranges', () => {
    const { set, get } = start({ A1: '1', A2: '2', A3: '=SUM(A1:A3)' });
    expect(get('A3')).toBe('#CYCLE!');
    set({ A3: '=SUM(A1:A2)' });
    expect(get('A3')).toBe(3);
  });

  it('gives the same whether loaded or typed', () => {
    const cells = { A1: '=B1+C1', B1: '=A1', C1: '=IFERROR(B1,0)', D1: '=IFERROR(C1,"none")', E1: '=D1' };
    const typed = start({});
    for (const [name, text] of Object.entries(cells)) typed.set({ [name]: text });
    const loaded = start(cells);
    for (const name of Object.keys(cells)) expect(typed.get(name)).toBe(loaded.get(name));
    expect(loaded.get('C1')).toBe('#CYCLE!');
    expect(loaded.get('E1')).toBe('none');
  });
});
