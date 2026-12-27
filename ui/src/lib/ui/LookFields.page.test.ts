import { flushSync, mount, unmount } from 'svelte';
import { afterEach, expect, it, vi } from 'vitest';

vi.mock('../api', async (original) => ({ ...(await original<typeof import('../api')>()), call: async () => null }));

import type { Look, OwnLook } from '../look';
import LookFields from './LookFields.svelte';

const look: Look = { face: 'literata', size: 19, leading: 1.7, measure: 66, paragraphs: 'space', justify: false, spelling: true };
const onset = vi.fn();

let page: Record<string, unknown> | undefined;
function show(look: Look, own?: OwnLook) {
  if (page) void unmount(page);
  page = mount(LookFields, { target: document.body, props: { look, own, ontry: () => {}, onset } });
  flushSync();
}
afterEach(() => void unmount(page!));

const spelling = () => [...document.querySelectorAll('label')].find((label) => label.textContent?.includes('Check spelling'))?.querySelector('input');
const back = () => document.querySelector<HTMLButtonElement>('[aria-label="Spelling: back to the default"]');

it('switches spelling off for one note, and back to the default', () => {
  // The page of the settings has a switch of its own.
  show(look);
  expect(spelling()).toBeUndefined();
  show(look, {});
  expect([spelling()!.checked, back()]).toEqual([true, null]);
  spelling()!.click();
  expect(onset).toHaveBeenLastCalledWith({ spelling: false });
  show({ ...look, spelling: false }, { spelling: false });
  expect(spelling()!.checked).toBe(false);
  back()!.click();
  expect(onset).toHaveBeenLastCalledWith({ spelling: undefined });
});
