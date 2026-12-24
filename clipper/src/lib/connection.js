/** Talking to HuangNotes, and what to say when it doesn't work. */
import { api } from './api.js';

/** Where the desktop app listens once the clipper is turned on in it. */
export const COMPUTER = 'http://127.0.0.1:47611';

/** @typedef {{ place: 'computer' | 'server', address: string, code: string }} Connection */

/** A sentence for the person at the screen: what went wrong and what to do. */
export class Failure extends Error {}

const LOCAL = /^(localhost|127\.0\.0\.1)$/;

/**
 * The address of a server as someone may type or paste it, made complete.
 * @param {string} typed
 * @returns {string}
 * @throws {Failure}
 */
export function serverAddress(typed) {
  let text = typed.trim();
  if (!text) throw new Failure('Enter the address of the server.');
  if (!/^[a-z][a-z\d+.-]*:\/\//i.test(text)) text = `${/^(localhost|127\.)/.test(text) ? 'http' : 'https'}://${text}`;
  let url;
  try {
    url = new URL(text);
  } catch {
    throw new Failure('This is not an address. It looks like https://notes.example.org.');
  }
  // The code and the clippings could be read on the way.
  if (url.protocol !== 'https:' && !(url.protocol === 'http:' && LOCAL.test(url.hostname))) {
    throw new Failure('The address of a server has to start with https://.');
  }
  return url.origin + url.pathname.replace(/\/+(clip(\/hello)?)?\/*$/, '');
}

/**
 * The permission to reach an address. Firefox knows no ports in it.
 * @param {string} address
 * @returns {{ origins: string[] }}
 */
export function permissionFor(address) {
  // The app's own is in the manifest, with its port where the browser allows one.
  if (address === COMPUTER) return { origins: api.runtime.getManifest().host_permissions };
  const { protocol, hostname } = new URL(address);
  return { origins: [`${protocol}//${hostname}/*`] };
}

/** @param {Connection} to */
export function silence(to) {
  return to.place === 'computer'
    ? "HuangNotes didn't answer. Start it, and turn the clipper on under Settings > Web clipper."
    : `The server at ${new URL(to.address).host} can't be reached. Check that it is running, and check the address in the clipper's settings.`;
}

/**
 * What to say about an answer that is not the right one.
 * @param {Connection} to
 * @param {number} status
 * @param {string} [said]  the text of the answer
 */
export function refusal(to, status, said) {
  const { host } = new URL(to.address);
  const onComputer = to.place === 'computer';
  switch (status) {
    case 400:
      return said || "HuangNotes can't read this clipping.";
    case 401:
      return onComputer
        ? "The code doesn't match. Copy it again from Settings > Web clipper in HuangNotes and enter it in the clipper's settings."
        : "The code doesn't match. Make a new one on the server and enter it in the clipper's settings.";
    case 413:
      return onComputer
        ? 'This is too much for one clipping. Select a part of the page and save that.'
        : `This is too much for ${host}. Allow larger uploads in the proxy in front of the server, or select a part of the page and save that.`;
    case 502:
    case 503:
    case 504:
      return `HuangNotes isn't running on ${host}. Start it there and try again.`;
    default:
      return status < 500
        ? `There is no HuangNotes at ${to.address}. Check the address in the clipper's settings.`
        : `HuangNotes answered with an error (${status}). Try again.`;
  }
}

/**
 * @param {Connection} to
 * @param {string} path
 * @param {RequestInit} init
 * @returns {Promise<Response>}
 */
async function ask(to, path, init) {
  if (!to.code) throw new Failure("Enter the code from HuangNotes in the clipper's settings first.");
  const { host } = new URL(to.address);
  let response;
  try {
    response = await fetch(to.address + path, {
      ...init,
      headers: { ...init.headers, Authorization: `Bearer ${to.code}` },
      credentials: 'omit',
      cache: 'no-store',
      // A clipping goes to the address that was entered and to no other.
      redirect: 'manual',
    });
  } catch {
    const allowed = await api.permissions.contains(permissionFor(to.address));
    throw new Failure(
      allowed ? silence(to) : `The browser doesn't let the clipper reach ${host}. Save the clipper's settings again and allow it.`,
    );
  }
  if (response.type === 'opaqueredirect') {
    throw new Failure(`${host} sends the clipper on to another address. Enter that one in the clipper's settings.`);
  }
  if (!response.ok) throw new Failure(refusal(to, response.status, await response.text().catch(() => '')));
  return response;
}

/**
 * Checks the address and the code.
 * @param {Connection} to
 */
export async function hello(to) {
  const response = await ask(to, '/clip/hello', { signal: AbortSignal.timeout(10_000) });
  const answer = await response.json().catch(() => null);
  // Any website answers something.
  if (answer?.app !== 'HuangNotes') throw new Failure(refusal(to, 404));
}

/**
 * @typedef {object} Clip
 * @property {string} title
 * @property {string} url
 * @property {string} html
 * @property {string[]} tags
 * @property {{ url: string, data: string }[]} images
 */

/**
 * @param {Connection} to
 * @param {Clip} clip
 */
export async function send(to, clip) {
  await ask(to, '/clip', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(clip),
    // Eighty megabytes take a while over a home connection.
    signal: AbortSignal.timeout(600_000),
  });
}
