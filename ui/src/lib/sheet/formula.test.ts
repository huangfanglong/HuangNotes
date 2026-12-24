import { describe, expect, it } from 'vitest';
import { cellName, parseCell } from './address';
import { toSerial } from './dates';
import { calculate, parseFormula, type Scope } from './formula';
import { CellError, Day, readLiteral, toText, type Value } from './values';

const TODAY = toSerial(2026, 12, 24);

/** A small sheet written as rows of typed text. */
function sheet(rows: string[][] = []): Scope {
  const value = (row: number, col: number): Value => {
    const text = rows[row]?.[col] ?? '';
    return text.startsWith('=') ? calculate(parseFormula(text), scope) : readLiteral(text);
  };
  const scope: Scope = {
    rows: 20,
    columns: 10,
    today: TODAY,
    value,
    each({ top, left, bottom, right }, visit) {
      for (let row = top; row <= Math.min(bottom, rows.length - 1); row++) {
        for (let col = left; col <= Math.min(right, 9); col++) {
          const found = value(row, col);
          if (found !== null) visit(found, row, col);
        }
      }
    },
  };
  return scope;
}

function result(formula: string, rows?: string[][]): string | number | boolean | null {
  const value = calculate(parseFormula(formula), sheet(rows));
  if (value instanceof CellError) return value.code;
  return value instanceof Day ? toText(value) : value;
}

describe('operators', () => {
  it.each([
    ['=1+2*3', 7],
    ['=(1+2)*3', 9],
    ['=10-4-3', 3],
    ['=2^3^2', 64],
    ['=-2^2', 4],
    ['=0-2^2', -4],
    ['=2^-1', 0.5],
    ['=--"3"', 3],
    ['=50%*200', 100],
    ['=5%%', 0.0005],
    ['=7/2', 3.5],
    ['="a"&1&TRUE', 'a1TRUE'],
    ['=1&2+3', '15'],
    ['=1+1=2', true],
    ['="B"="b"', true],
    ['="a"<>"á"', true],
    ['=2<10', true],
    ['="2"<10', false],
    ['=3>=3', true],
    ['=1.5e3+.5', 1500.5],
    ['=1/0', '#DIV/0!'],
    ['="x"+1', '#VALUE!'],
    ['=" 12 "+1', 13],
  ])('%s', (formula, expected) => expect(result(formula)).toBe(expected));

  it('reads what a Chinese input method types', () => {
    expect(result('＝SUM（A1：A3，10）', [['1'], ['2'], ['3']])).toBe(16);
    expect(result('=IF(TRUE,“好”&"“好”","")')).toBe('好“好”');
  });

  it('forgives parentheses left open at the end', () => {
    expect(result('=SUM(1,(2+3')).toBe(6);
  });

  it.each(['=1+', '=)', '=SUM(1', '=(1,2)', '=A1 A2', '=1 2', '="open', '=@', '=*2', `=${'('.repeat(5000)}1`])(
    'gives an error or a value for %s and never throws',
    (formula) => expect(() => result(formula)).not.toThrow(),
  );

  it('works out a sum of thousands of parts', () => {
    expect(result(`=${Array(20_000).fill('1').join('+')}`)).toBe(20_000);
  });
});

describe('references', () => {
  const rows = [['1', '2', 'x'], ['3', '4', ''], ['=A1+B2', '=C9', '=1/0']];
  it.each([
    ['=A1', 1],
    ['=$B$2*2', 8],
    ['=a3', 5],
    ['=C2', null],
    ['=C2+1', 1],
    ['=B3&"."', '.'],
    ['=SUM(A1:B2)', 10],
    ['=SUM(B2:A1)', 10],
    ['=SUM(A:A)', 9],
    ['=SUM(1:2)', 10],
    ['=SUM(A1:C3)', '#DIV/0!'],
    ['=A1:A2', '#VALUE!'],
    ['=ZZZ1', '#REF!'],
    ['=#REF!+1', '#REF!'],
    ['=nothing', '#NAME?'],
    ['=NOTHING(1)', '#NAME?'],
    ['=SUM', '#NAME?'],
    ['=LEFT()', '#VALUE!'],
  ])('%s', (formula, expected) => expect(result(formula, rows)).toBe(expected));

  it('names cells', () => {
    expect(['A', 'Z', 'AA', 'AZ', 'BA', 'ZZ', 'AAA'].map((name) => parseCell(`${name}1`)?.col)).toEqual([0, 25, 26, 51, 52, 701, 702]);
    expect(cellName(9, 702)).toBe('AAA10');
    expect(parseCell('A0')).toBeNull();
  });
});

describe('numbers', () => {
  const rows = [['4'], ['text'], ['TRUE'], ['1'], [''], ['10']];
  it.each([
    ['=SUM(A1:A6)', 15],
    ['=SUM(A1:A6,"5",TRUE)', 21],
    ['=AVERAGE(A1:A6)', 5],
    ['=AVERAGE(A2:A2)', '#DIV/0!'],
    ['=MIN(A1:A6)', 1],
    ['=MAX(A1:A6;99)', 99],
    ['=MAX(A2:A2)', 0],
    ['=MEDIAN(A1:A6)', 4],
    ['=MEDIAN(1,2,3,4)', 2.5],
    ['=COUNT(A1:A6)', 3],
    ['=COUNTA(A1:A6)', 5],
    ['=ROUND(1.005,2)', 1.01],
    ['=ROUND(-2.5)', -3],
    ['=ROUND(1234,-2)', 1200],
    ['=ROUNDUP(0.1+0.2,1)', 0.3],
    ['=ROUNDUP(-1.1)', -2],
    ['=ROUNDDOWN(1.99,1)', 1.9],
    ['=INT(-1.5)', -2],
    ['=ABS(-3)', 3],
    ['=MOD(-1,3)', 2],
    ['=MOD(1,0)', '#DIV/0!'],
    ['=SQRT(9)', 3],
    ['=SQRT(-1)', '#VALUE!'],
    ['=POWER(2,10)', 1024],
    ['=10^400', '#VALUE!'],
  ])('%s', (formula, expected) => expect(result(formula, rows)).toBe(expected));
});

describe('conditions', () => {
  it.each([
    ['=IF(1<2,"yes","no")', 'yes'],
    ['=IF(FALSE,1/0,2)', 2],
    ['=IF(FALSE,1)', false],
    ['=IF(1,,2)', null],
    ['=IFS(FALSE,1,TRUE,2)', 2],
    ['=IFS(FALSE,1)', '#N/A'],
    ['=IFERROR(1/0,"none")', 'none'],
    ['=IFERROR(5,"none")', 5],
    ['=AND(TRUE,1,0)', false],
    ['=OR(FALSE,1)', true],
    ['=NOT(FALSE)', true],
  ])('%s', (formula, expected) => expect(result(formula)).toBe(expected));
});

describe('text', () => {
  it.each([
    ['=CONCAT(A1:B2,"!")', 'MaiHoàng黄芳!'],
    ['=TEXTJOIN(", ",TRUE,A1:B3)', 'Mai, Hoàng, 黄芳'],
    ['=TEXTJOIN("-",FALSE,A1:B2)', 'Mai-Hoàng-黄芳-'],
    ['=LEN(A2)', 2],
    ['=LEN("😀")', 1],
    ['=LEFT(B1,2)&RIGHT(B1,2)', 'Hong'],
    ['=LEFT("abc")', 'a'],
    ['=MID("chapter",2,3)', 'hap'],
    ['=MID("chapter",9,3)', ''],
    ['=UPPER("đêm")', 'ĐÊM'],
    ['=LOWER("ĐÊM")', 'đêm'],
    ['=TRIM("  a   b ")', 'a b'],
    ['=FIND("a","banana",3)', 4],
    ['=FIND("A","banana")', '#VALUE!'],
    ['=SUBSTITUTE("a-b-c","-","+")', 'a+b+c'],
    ['=SUBSTITUTE("a-b-c","-","+",2)', 'a-b+c'],
  ])('%s', (formula, expected) => expect(result(formula, [['Mai', 'Hoàng'], ['黄芳', '']])).toBe(expected));
});

describe('conditions on ranges', () => {
  const rows = [
    ['Mai', '1200', '2026-01-05'],
    ['Lan', '800', '2026-02-01'],
    ['mai', '1500', '2026-03-09'],
    ['', '40', ''],
    ['Maiden', 'x', '2027-01-01'],
  ];
  it.each([
    ['=COUNTIF(A1:A5,"mai")', 2],
    ['=COUNTIF(A1:A5,"mai*")', 3],
    ['=COUNTIF(A1:A5,"?an")', 1],
    ['=COUNTIF(A1:A5,"")', 1],
    ['=COUNTIF(A1:A5,"<>")', 4],
    ['=COUNTIF(A1:A5,"<>mai")', 3],
    ['=COUNTIF(B1:B5,">=1200")', 2],
    ['=COUNTIF(B:B,800)', 1],
    ['=COUNTIF(C1:C5,">2026-01-31")', 3],
    ['=SUMIF(A1:A5,"mai",B1:B5)', 2700],
    ['=SUMIF(A1:A5,"mai",B1)', 2700],
    ['=SUMIF(B1:B5,"<1000")', 840],
    ['=AVERAGEIF(A1:A5,"mai",B1:B5)', 1350],
    ['=AVERAGEIF(A1:A5,"nobody",B1:B5)', '#DIV/0!'],
  ])('%s', (formula, expected) => expect(result(formula, rows)).toBe(expected));
});

describe('lookups', () => {
  const rows = [
    ['Huế', '0', 'low'],
    ['Đà Nẵng', '100', 'middle'],
    ['Hội An', '130', 'high'],
  ];
  it.each([
    ['=VLOOKUP("hội an",A1:C3,2,FALSE)', 130],
    ['=VLOOKUP("Hội*",A1:C3,3,0)', 'high'],
    ['=VLOOKUP("Saigon",A1:C3,2,FALSE)', '#N/A'],
    ['=VLOOKUP("Huế",A1:C3,4,FALSE)', '#REF!'],
    ['=VLOOKUP(120,B1:C3,2)', 'middle'],
    ['=XLOOKUP("Đà Nẵng",A1:A3,B1:B3)', 100],
    ['=XLOOKUP("Saigon",A1:A3,B1:B3,"far")', 'far'],
    ['=XLOOKUP(120,B1:B3,A1:A3,,1)', 'Hội An'],
    ['=XLOOKUP(120,B1:B3,A1:A3,,-1)', 'Đà Nẵng'],
    ['=XLOOKUP("low",A1:C1,A3:C3)', 'high'],
    ['=XLOOKUP(1,A1:A3,B1:B2)', '#VALUE!'],
    ['=MATCH(100,B1:B3,0)', 2],
    ['=MATCH(129,B1:B3)', 2],
    ['=MATCH(-1,B1:B3)', '#N/A'],
    ['=INDEX(A1:C3,2,3)', 'middle'],
    ['=INDEX(A1:A3,3)', 'Hội An'],
    ['=INDEX(A1:C1,3)', 'low'],
    ['=INDEX(A1:C3,4,1)', '#REF!'],
    ['=INDEX(A:A,MATCH("low",C:C,0))', 'Huế'],
  ])('%s', (formula, expected) => expect(result(formula, rows)).toBe(expected));
});

describe('dates', () => {
  const rows = [['2026-12-24', '24 Dec 1923', 'Dec 31, 2026', '2026年2月3日', '2026-02-30', '5/6/2026']];
  it.each([
    ['=A1+7', '2026-12-31'],
    ['=7+A1', '2026-12-31'],
    ['=C1-A1', 7],
    ['=A1-1', '2026-12-23'],
    ['=DATE(2026,14,1)', '2027-02-01'],
    ['=DATE(1815,6,18)', '1815-06-18'],
    ['=TODAY()-DATE(2026,12,1)', 23],
    ['=DAYS(A1,B1)', 37621],
    ['=YEAR(B1)&"-"&MONTH(B1)&"-"&DAY(B1)', '1923-12-24'],
    ['=DAY(D1)', 3],
    ['=WEEKDAY(A1)', 5],
    ['=WEEKDAY(A1,2)', 4],
    ['=WEEKDAY(A1,3)', 3],
    ['=WEEKDAY(DATE(1815,6,18))', 1],
    ['=EDATE(DATE(2026,1,31),1)', '2026-02-28'],
    ['=EDATE(A1,-12)', '2025-12-24'],
    ['=MAX(A1:C1)', '2026-12-31'],
    ['=IF(A1>B1,A1,B1)', '2026-12-24'],
    ['=COUNT(A1:F1)', 4],
    ['=DATE(2026,1,1)="2026-01-01"', false],
    ['=YEAR("2026-05-01")', 2026],
    ['=YEAR("May")', '#VALUE!'],
    ['=A1*1', 46380],
  ])('%s', (formula, expected) => expect(result(formula, rows)).toBe(expected));
});
