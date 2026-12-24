/** Firefox calls it `browser`; Chrome, Edge and Brave call it `chrome`. */
export const api = /** @type {any} */ (globalThis).browser ?? /** @type {any} */ (globalThis).chrome;

/** @typedef {{ id?: number, url?: string, title?: string }} Tab */

/**
 * @typedef {object} Port
 * @property {(message: unknown) => void} postMessage
 * @property {() => void} disconnect
 * @property {{ addListener(run: (message: any) => void): void }} onMessage
 * @property {{ addListener(run: () => void): void }} onDisconnect
 */
