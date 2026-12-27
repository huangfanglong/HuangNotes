// Prints the lists in src/collate.rs, in the order a browser has for English: node crates/sheet/scripts/order.mjs
const letters = new Intl.Collator('en', { sensitivity: 'base' });
const accents = new Intl.Collator('en', { sensitivity: 'accent' });
const own = (c) => c.normalize('NFKD') === c && c.toLowerCase() === c;

function list(ranges, fits) {
  const all = ranges.flatMap(([from, to]) => Array.from({ length: to - from + 1 }, (_, i) => String.fromCodePoint(from + i)));
  const found = all.filter((c) => own(c) && fits.test(c) && letters.compare(c, '') !== 0).sort(letters.compare);
  return found.filter((c, i) => i === 0 || letters.compare(found[i - 1], c) !== 0).join('');
}

console.log('SIGNS and CURRENCIES', JSON.stringify(list([[1, 0x24f], [0x2010, 0x205e], [0x20a0, 0x20c0], [0x3001, 0x301f]], /[^\p{L}\p{N}\p{M}]/u)));
console.log('LETTERS', list([[0x61, 0x2af]], /(?=\p{L})\p{Script=Latin}/u));
console.log(list([[0x370, 0x3ff]], /(?=\p{L})\p{Script=Greek}/u));
console.log(list([[0x400, 0x52f]], /(?=\p{L})\p{Script=Cyrillic}/u));
const marks = Array.from({ length: 0x63 }, (_, i) => String.fromCodePoint(0x300 + i)).filter((c) => own(c) && accents.compare(`a${c}`, 'a') !== 0);
console.log('ACCENTS', marks.sort((a, b) => accents.compare(`a${a}`, `a${b}`)).map((c) => c.charCodeAt(0).toString(16)).join(' '));
