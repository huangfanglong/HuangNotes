import { flushSync, mount, unmount } from 'svelte';
import { expect, it, vi } from 'vitest';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../../lib/api', async (original) => ({
  ...(await original<typeof import('../../lib/api')>()),
  call: core.call,
}));

import LicenseSettings from './LicenseSettings.svelte';

it('shows the license or the parts by others', async () => {
  const text = (words: string) => ({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: words }] }] });
  core.call.mockImplementation((_: string, { parts }: { parts: boolean }) => Promise.resolve(text(parts ? 'Fonts and icons' : 'Preamble')));
  const page = mount(LicenseSettings, { target: document.body });
  const shown = () => document.querySelector('.manuscript')?.textContent;
  await vi.waitFor(() => expect(shown()).toBe('Preamble'));
  expect(core.call).toHaveBeenLastCalledWith('license.text', { parts: false });

  const button = [...document.querySelectorAll('button')].find((b) => b.textContent === 'Parts by others')!;
  button.click();
  flushSync();
  await vi.waitFor(() => expect(shown()).toBe('Fonts and icons'));
  expect(button.getAttribute('aria-checked')).toBe('true');
  await unmount(page);
});
