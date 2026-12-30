import { expect, it } from 'vitest';
import { question } from './underway';

// The same cases are in crates/ui/src/underway.rs.
it('names what is missing', () => {
  expect(question(['Dusk'], 'Export').title).toBe('Export without the text of “Dusk”?');
  const two = question(['Dawn', ''], 'Export');
  expect(two.title).toBe('Export without the text of 2 notes?');
  expect(two.text).toContain(': “Dawn” and a note without a title. After');
  expect(question(['1', '2', '3', '4', '5', '6', '7'], 'Export').text).toContain(': “1”, “2”, “3”, “4”, “5” and 2 more. After');
});
