import { existsSync, readFileSync } from 'node:fs';
import { expect, it } from 'vitest';
import { manifest } from '../manifest.js';

const chrome = /** @type {any} */ (manifest('chrome', '1.2.3'));
const firefox = /** @type {any} */ (manifest('firefox', '1.2.3'));

it('enters no page by itself', () => {
  for (const made of [chrome, firefox]) {
    expect(made).not.toHaveProperty('content_scripts');
    expect(made.permissions).toEqual(['activeTab', 'contextMenus', 'scripting', 'storage']);
    expect(made.host_permissions).toHaveLength(1);
    expect(made.host_permissions[0]).toMatch(/^http:\/\/127\.0\.0\.1[:/]/);
  }
});

it('gives each browser what it understands', () => {
  expect(chrome.background).toEqual({ service_worker: 'background.js', type: 'module' });
  expect(chrome).not.toHaveProperty('browser_specific_settings');
  expect(firefox.background).toEqual({ scripts: ['background.js'], type: 'module' });
  expect(firefox.browser_specific_settings.gecko.id).toBe('clipper@huangnotes.local');
  // Firefox refuses patterns with a port.
  for (const pattern of [...firefox.host_permissions, ...firefox.optional_host_permissions]) expect(pattern).not.toMatch(/:\d/);
});

it('names files that exist', () => {
  for (const file of /** @type {string[]} */ (Object.values(chrome.icons))) {
    const png = readFileSync(new URL(`../${file}`, import.meta.url));
    const size = Number(/(\d+)\.png/.exec(file)?.[1]);
    expect([png.readUInt32BE(16), png.readUInt32BE(20)]).toEqual([size, size]);
  }
  for (const file of [chrome.action.default_popup, chrome.options_ui.page, chrome.background.service_worker]) {
    expect(existsSync(new URL(`../src/${file}`, import.meta.url))).toBe(true);
  }
});
