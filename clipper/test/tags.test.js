import { expect, it } from 'vitest';
import { splitTags } from '../src/lib/tags.js';

it.each([
  ['', []],
  [' , ,', []],
  ['Research, salt trade ,  #Danakil', ['Research', 'salt trade', 'Danakil']],
  ['研究，盐路、长安', ['研究', '盐路', '长安']],
  ['Salt, salt, SALT', ['Salt']],
  ['C#, two\n words', ['C#', 'two words']],
])('%j', (text, tags) => {
  expect(splitTags(text)).toEqual(tags);
});
