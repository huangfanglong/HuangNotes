/** Reaching from the extension into a page. */
import { api } from './api.js';
import { Failure } from './connection.js';

/**
 * Puts page.js into a frame. Fails where extensions may not go: the browser's
 * own pages, its store, PDF files, frames of other sites.
 * @param {number} tabId
 * @param {number} [frameId]
 */
export async function enter(tabId, frameId = 0) {
  await api.scripting.executeScript({
    target: { tabId, frameIds: [frameId] },
    files: ['page.js'],
    // A page that never stops loading can be read all the same.
    injectImmediately: true,
  });
}

/**
 * Calls a function of page/main.js in a frame that has been entered.
 * @param {number} tabId
 * @param {number} frameId
 * @param {string} name
 * @param {...unknown} args
 * @returns {Promise<any>}
 */
export async function inPage(tabId, frameId, name, ...args) {
  const [answer] = await api.scripting.executeScript({
    target: { tabId, frameIds: [frameId] },
    injectImmediately: true,
    args: [name, args],
    // What is thrown in a page doesn't find its way out by itself.
    func: async (/** @type {string} */ name, /** @type {unknown[]} */ args) => {
      try {
        return { value: await /** @type {any} */ (globalThis).huangnotesClipper[name](...args) };
      } catch (e) {
        return { error: String(/** @type {Error} */ (e).message) };
      }
    },
  });
  if (!answer?.result) throw new Failure('The page was closed before it was saved.');
  if (answer.result.error) throw new Failure(answer.result.error);
  return answer.result.value;
}
