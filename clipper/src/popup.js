import { api } from './lib/api.js';
import { enter, inPage } from './lib/page.js';
import { connection, readSettings } from './lib/settings.js';
import { splitTags } from './lib/tags.js';

/** @typedef {import('./page/main.js').What} What */
/** @typedef {import('./page/main.js').Size} Size */
/** @typedef {import('./page/main.js').Survey} Survey */

/** @template {HTMLElement} T @param {string} id */
const byId = (id) => /** @type {T} */ (document.getElementById(id));

const form = /** @type {HTMLFormElement} */ (byId('clip'));
const wish = /** @type {HTMLFieldSetElement} */ (byId('wish'));
const saveButton = /** @type {HTMLButtonElement} */ (byId('save'));
const settingsButton = byId('settings');
const state = byId('state');
const title = /** @type {HTMLInputElement} */ (form.elements.namedItem('title'));
const tags = /** @type {HTMLInputElement} */ (form.elements.namedItem('tags'));
const choices = /** @type {HTMLInputElement[]} */ ([...form.querySelectorAll('input[name="what"]')]);
/** Names of the fields that somebody changed. */
const touched = new Set();
form.addEventListener('input', ({ target }) => touched.add(/** @type {HTMLInputElement} */ (target).name));

/** @param {'busy' | 'good' | 'bad'} kind @param {string} text */
function say(kind, text) {
  // Not every picture that arrives has to be read out.
  state.ariaLive = kind === 'busy' ? 'off' : 'polite';
  state.dataset.kind = kind;
  state.textContent = text;
}

/** Shows a sentence where the form would be. @param {string} text */
function sayInstead(text) {
  form.hidden = saveButton.hidden = true;
  byId('notice').hidden = false;
  byId('notice').textContent = text;
}

/** @param {boolean} on */
function wait(on) {
  wish.disabled = saveButton.disabled = on;
  form.ariaBusy = String(on);
}

/** @param {number} n @param {string} one */
const plural = (n, one) => `${n.toLocaleString()} ${one}${n === 1 ? '' : 's'}`;

/** @param {Size} size */
const sizeText = ({ words, pictures }) =>
  [words && plural(words, 'word'), pictures && plural(pictures, 'picture')].filter(Boolean).join(', ');

/**
 * Shows what there is to save. What was picked in the meantime stays picked.
 * @param {Survey['sizes']} sizes
 * @param {What} first
 */
function offer(sizes, first) {
  const missing = { article: 'None found', page: 'Empty', selection: '', link: '' };
  const picked = choices.find((choice) => choice.checked && touched.has('what'))?.value;
  if (picked === 'link' || (picked === 'page' && sizes.page) || (picked === 'article' && sizes.article)) first = picked;
  for (const choice of choices) {
    const what = /** @type {What} */ (choice.value);
    const row = /** @type {HTMLElement} */ (choice.closest('label'));
    const size = sizes[what];
    if (what === 'selection') row.hidden = !size;
    choice.disabled = !size && what !== 'link';
    choice.checked = what === first;
    /** @type {HTMLElement} */ (row.querySelector('.size')).textContent = size ? sizeText(size) : missing[what];
  }
}

/**
 * Null where the clipper may not enter, or where the page is too busy with
 * itself to answer.
 * @param {number} tabId
 * @returns {Promise<Survey | null>}
 */
async function survey(tabId) {
  const slow = setTimeout(() => say('busy', 'Reading the page'), 400);
  const answer = enter(tabId).then(() => inPage(tabId, 0, 'survey'));
  const patience = new Promise((resolve) => setTimeout(resolve, 15_000, null));
  const found = await Promise.race([answer, patience]).catch(() => null);
  clearTimeout(slow);
  say('busy', '');
  return found;
}

/** @param {import('./lib/api.js').Tab} tab */
function save({ id: tabId, url }) {
  let isDone = false;
  /** @type {import('./lib/api.js').Port} */
  const port = api.runtime.connect();
  port.onMessage.addListener((/** @type {{ kind: 'busy' | 'good' | 'bad', text: string }} */ { kind, text }) => {
    say(kind, text);
    if (kind === 'busy') return;
    isDone = true;
    port.disconnect();
    if (kind === 'good') {
      saveButton.textContent = 'Saved';
      // A longer sentence is about pictures that didn't come along.
      setTimeout(() => window.close(), text.length < 30 ? 1200 : 6000);
    } else {
      wait(false);
      saveButton.focus();
    }
  });
  port.onDisconnect.addListener(() => {
    if (isDone) return;
    wait(false);
    say('bad', 'The browser stopped the clipper before it was done. Try again.');
  });
  wait(true);
  say('busy', 'Connecting to HuangNotes');
  const what = choices.find((choice) => choice.checked)?.value;
  port.postMessage({ tabId, url, what, title: title.value.trim(), tags: splitTags(tags.value) });
}

async function start() {
  if (!connection(await readSettings()).code) {
    sayInstead("The clipper isn't connected to HuangNotes yet. Enter the code from the app in the clipper's settings.");
    settingsButton.className = 'solid';
    settingsButton.textContent = 'Open settings';
    settingsButton.focus();
    return;
  }
  /** @type {import('./lib/api.js').Tab[]} */
  const [tab = {}] = await api.tabs.query({ active: true, currentWindow: true });
  const address = tab.url ?? '';
  title.value = tab.title ?? '';
  const found = tab.id === undefined ? null : await survey(tab.id);
  if (!found && !/^https?:/.test(address)) {
    sayInstead(
      address.startsWith('file:')
        ? "To save files of this computer, allow the clipper access to file URLs on the browser's extensions page."
        : "The browser keeps extensions out of this page, so it can't be saved.",
    );
    return;
  }
  if (found?.title && !touched.has('title')) title.value = found.title;
  if (!found) say('busy', "The clipper can't read this page, but it can save the link.");
  offer(found?.sizes ?? {}, found?.first ?? 'link');
  wait(false);
  // From here Enter saves, and the arrow keys pick something else.
  if (document.activeElement === document.body) choices.find((choice) => choice.checked)?.focus();
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    save(tab);
  });
}

settingsButton.addEventListener('click', async () => {
  await api.runtime.openOptionsPage();
  window.close();
});

start();
