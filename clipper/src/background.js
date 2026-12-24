/**
 * Does the saving, for the popup and for the context menu. It goes on here if
 * the popup is closed in the middle of it.
 */
import { api } from './lib/api.js';
import { fromClick } from './lib/click.js';
import { Failure, hello, permissionFor, send } from './lib/connection.js';
import { enter, inPage } from './lib/page.js';
import { LIMITS, gather, getPicture, outcome } from './lib/pictures.js';
import { connection, readSettings } from './lib/settings.js';

/** @typedef {import('./lib/api.js').Port} Port */
/** @typedef {import('./lib/api.js').Tab} Tab */
/** @typedef {import('./lib/click.js').Click} Click */
/** @typedef {import('./lib/pictures.js').File} File */
/** @typedef {import('./lib/pictures.js').Lack} Lack */
/** @typedef {import('./page/main.js').Found} Found */
/** @typedef {'busy' | 'good' | 'bad'} Kind */
/** @typedef {(kind: Kind, text: string) => void} Tell */
/** @typedef {{ tabId: number, what: string, title: string, tags: string[], url?: string }} Wish  from the popup */

/** @type {{ id: 'selection' | 'image' | 'link' | 'page', title: string }[]} */
const MENU = [
  { id: 'selection', title: 'Save selection to HuangNotes' },
  { id: 'image', title: 'Save picture to HuangNotes' },
  { id: 'link', title: 'Save link to HuangNotes' },
  { id: 'page', title: 'Save page to HuangNotes' },
];

/**
 * The page asks first, because it may see what only its reader may. Another
 * site can keep its pictures from the page. The clipper can still get those by
 * itself, if that was allowed in its settings.
 * @param {number} tabId
 * @param {number} frameId
 * @param {import('./lib/pictures.js').Picture} picture
 * @returns {Promise<File | Lack>}
 */
async function fetchPicture(tabId, frameId, { url, other }) {
  /** @type {Lack} */
  let lack = 'gone';
  for (const address of other ? [url, other] : [url]) {
    /** @type {File | Lack} */
    let file = await inPage(tabId, frameId, 'getPicture', address, LIMITS.each).catch(() => 'barred');
    if (file === 'barred' && (await api.permissions.contains(permissionFor(address)))) {
      file = await getPicture(address, LIMITS.each, { credentials: 'include' });
      if (file === 'barred') file = 'gone';
    }
    if (typeof file !== 'string') return file;
    lack = file;
  }
  return lack;
}

/**
 * @param {{ tabId: number, frameId: number, title?: string, tags?: string[] }} wish
 * @param {() => Promise<Found>} take
 * @param {Tell} tell
 */
async function save({ tabId, frameId, title, tags = [] }, take, tell) {
  // Browsers stop what makes no call for half a minute, uploads included.
  const awake = setInterval(() => api.runtime.getPlatformInfo(), 20_000);
  try {
    const to = connection(await readSettings());
    // Before any picture is fetched for nothing.
    await hello(to);
    tell('busy', 'Reading the page');
    const found = await take();
    const { images, lacking } = await gather(
      found.pictures,
      (picture) => fetchPicture(tabId, frameId, picture),
      (done, of) => tell('busy', `Copying pictures, ${done} of ${of}`),
      LIMITS.all - found.html.length,
    );
    tell('busy', 'Sending');
    await send(to, { title: title || found.title, url: found.url, html: found.html, tags, images });
    tell('good', outcome(lacking));
  } catch (e) {
    tell('bad', /** @type {Error} */ (e).message);
  } finally {
    clearInterval(awake);
  }
}

/**
 * Speaks in the corner of the page, where there is no popup.
 * @param {number} tabId
 * @returns {Tell}
 */
function inCorner(tabId) {
  let last = '';
  let before = Promise.resolve();
  /** @type {(kind: Kind, text: string) => Promise<void>} */
  const say = async (kind, text) => {
    try {
      await inPage(tabId, 0, 'notice', text, kind);
    } catch {
      // Where the clipper can't enter, its button has to do.
      await api.action.setBadgeText({ tabId, text: { busy: '...', good: 'OK', bad: '!' }[kind] });
      await api.action.setTitle({ tabId, title: text });
    }
  };
  return (kind, text) => {
    // Out there nobody follows picture by picture.
    const words = kind === 'busy' ? 'Saving to HuangNotes' : text;
    if (words === last) return;
    last = words;
    // One after the other, or the last word may not be the last.
    before = before.then(() => say(kind, words)).catch(() => {});
  };
}

api.runtime.onConnect.addListener((/** @type {Port} */ port) => {
  let isOpen = true;
  port.onDisconnect.addListener(() => (isOpen = false));
  port.onMessage.addListener((/** @type {Wish} */ { tabId, what, title, tags, url }) => {
    const aside = inCorner(tabId);
    const take = async () => {
      try {
        await enter(tabId);
      } catch {
        if (what === 'link') return fromClick({ menuItemId: 'page' }, { title, url });
        throw new Failure("The page can't be read any more. Load it again and save it then.");
      }
      return inPage(tabId, 0, 'extract', what);
    };
    save({ tabId, frameId: 0, title, tags }, take, (kind, text) => {
      if (isOpen) port.postMessage({ kind, text });
      else if (kind !== 'busy') aside(kind, text);
    });
  });
});

api.contextMenus.onClicked.addListener(async (/** @type {Click} */ click, /** @type {Tab | undefined} */ tab) => {
  const tabId = tab?.id ?? -1;
  if (!connection(await readSettings()).code) return api.runtime.openOptionsPage();
  // The notice belongs to the page, the click may have been in a frame of it.
  await enter(tabId).catch(() => {});
  const frameId = click.menuItemId === 'page' ? 0 : (click.frameId ?? 0);
  const take = async () => {
    try {
      await enter(tabId, frameId);
    } catch {
      return fromClick(click, tab ?? {});
    }
    switch (click.menuItemId) {
      case 'selection':
        return inPage(tabId, frameId, 'extract', 'selection');
      case 'image':
        return inPage(tabId, frameId, 'picture', click.srcUrl);
      case 'link':
        return inPage(tabId, frameId, 'link', click.linkUrl);
      default:
        return inPage(tabId, frameId, 'extract', 'best');
    }
  };
  await save({ tabId, frameId }, take, inCorner(tabId));
});

api.runtime.onInstalled.addListener(async (/** @type {{ reason: string }} */ { reason }) => {
  await api.contextMenus.removeAll();
  for (const { id, title } of MENU) api.contextMenus.create({ id, title, contexts: [id] });
  // Nothing works before the code is entered.
  if (reason === 'install') await api.runtime.openOptionsPage();
});
