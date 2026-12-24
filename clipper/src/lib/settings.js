/** Where clippings go. Kept in this browser only: `storage.sync` would send the code to its maker. */
import { api } from './api.js';
import { COMPUTER } from './connection.js';

/**
 * Each place has a code of its own, so that switching between them loses none.
 * @typedef {object} Settings
 * @property {'computer' | 'server'} place
 * @property {string} server  its address
 * @property {{ computer: string, server: string }} codes
 */

/** @returns {Promise<Settings>} */
export async function readSettings() {
  const { place = 'computer', server = '', codes } = await api.storage.local.get(['place', 'server', 'codes']);
  return { place, server, codes: { computer: '', server: '', ...codes } };
}

/** @param {Settings} settings */
export const writeSettings = (settings) => api.storage.local.set(settings);

/**
 * @param {Settings} settings
 * @returns {import('./connection.js').Connection}
 */
export function connection({ place, server, codes }) {
  return { place, address: place === 'server' ? server : COMPUTER, code: codes[place] };
}
