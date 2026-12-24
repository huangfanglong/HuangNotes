import { describe, expect, it } from 'vitest';
import { readForeign, readHtml, readText, writeHtml, writeText } from './clipboard';

const copied = (rows: string[][]) =>
  rows.map((cells) => cells.map((text) => ({ cell: { v: text }, shown: { text, kind: 'text' as const } })));

describe('tab-separated text', () => {
  it.each([
    ['one', [['one']]],
    ['a\tb\r\nc\td\r\n', [['a', 'b'], ['c', 'd']]],
    ['a\t\n\tb', [['a', ''], ['', 'b']]],
    ['a\n\nb', [['a'], [''], ['b']]],
    ['"first\nsecond"\tb', [['first\nsecond', 'b']]],
    ['"first\r\nsecond"\r\nb', [['first\nsecond'], ['b']]],
    ['"say ""hi"""\tb', [['say "hi"', 'b']]],
    ['"a\tb"', [['a\tb']]],
    // Dialogue keeps its quotation marks.
    ['"Where are you?"\n"Here," she said.', [['"Where are you?"'], ['"Here," she said.']]],
    ['"open\nnext', [['"open'], ['next']]],
    ['', [['']]],
  ])('%j', (text, rows) => expect(readText(text)).toEqual(rows));

  it('comes back as it went out', () => {
    const rows = [['a', 'two\nlines', '"quoted"'], ['tab\there', '', '=1+1'], ['a "b" c', '"', '黄芳']];
    expect(readText(writeText(copied(rows)))).toEqual(rows);
  });
});

describe('HTML tables', () => {
  it('reads what Excel writes', () => {
    const html = `<html xmlns:x="urn:schemas-microsoft-com:office:excel"><head><style><!--table {mso-x:"<td>";} --></style></head>
<body><table border=0 cellpadding=0 width=128 style='border-collapse:collapse'>
<!--StartFragment-->
 <col width=64 span=2 style='width:48pt'>
 <tr height=20 style='height:15.0pt'>
  <td height=20 class=xl65 width=64 style='font-weight:700'>Name</td>
  <td align=right width=64>1,200</td>
 </tr>
 <tr height=20>
  <td>two<br style="mso-data-placement:same-cell">
    lines</td>
  <td></td>
 </tr>
<!--EndFragment--></table></body></html>`;
    expect(readHtml(html)).toEqual([
      [{ v: 'Name', bold: true }, { v: '1,200' }],
      [{ v: 'two\nlines' }, { v: '' }],
    ]);
  });

  it('reads tables of web pages and text editors', () => {
    const html =
      '<meta charset="utf-8"><table><tbody><tr><th colspan="2"><p>Chapters &amp; scenes</p></th></tr>' +
      '<tr><td rowspan="2" style="text-align: center">A&nbsp;&lt;1&gt;</td><td><p>one</p><p>two</p></td></tr>' +
      '<tr><td><table><tr><td>inner</td></tr></table></td></tr></tbody></table>';
    expect(readHtml(html)).toEqual([
      [{ v: 'Chapters & scenes', bold: true }, {}],
      [{ v: 'A <1>', align: 'center' }, { v: 'one\ntwo' }],
      [{}, { v: 'inner' }],
    ]);
  });

  it('leaves everything that is more than a table to the plain text', () => {
    expect(readHtml('<p>Before</p><table><tr><td>x</td></tr></table>')).toBeNull();
    expect(readHtml('<table><tr><td>x</td></tr></table> after')).toBeNull();
    expect(readHtml('<b>only</b>')).toBeNull();
    expect(readHtml('')).toBeNull();
  });

  it('comes back as it went out', () => {
    const rows = [['a & b', 'two\nlines'], ['<i>', '"q"']];
    expect(readHtml(writeHtml(copied(rows)))).toEqual(rows.map((cells) => cells.map((v) => ({ v }))));
  });

  it('keeps Excel from reading a text as a number', () => {
    expect(writeHtml(copied([['007']]))).toContain('mso-number-format');
    expect(writeHtml(copied([['Bond']]))).not.toContain('mso-number-format');
  });
});

it('takes texts from the plain form and looks from the table', () => {
  const html = '<table><tr><td><b>a  b</b></td><td>c</td></tr></table>';
  expect(readForeign(html, 'a  b\tc')).toEqual({ rows: [[{ v: 'a  b', bold: true }, { v: 'c' }]] });
  expect(readForeign('', 'a\tb')).toEqual({ rows: [[{ v: 'a' }, { v: 'b' }]] });
  expect(readForeign('', '')).toBeNull();
});
