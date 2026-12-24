import { api } from './lib/api.js';
import { COMPUTER, Failure, hello, permissionFor, serverAddress } from './lib/connection.js';
import { readSettings, writeSettings } from './lib/settings.js';

/** What the pictures of any page may need. */
const ALL_SITES = { origins: ['https://*/*'] };

/** @template {HTMLElement} T @param {string} id */
const byId = (id) => /** @type {T} */ (document.getElementById(id));

const form = /** @type {HTMLFormElement} */ (byId('connection'));
const state = byId('state');
const allowButton = byId('allow');
/** @param {string} name */
const control = (name) => /** @type {HTMLInputElement} */ (form.elements.namedItem(name));

const settings = await readSettings();

/** @param {'busy' | 'good' | 'bad'} kind @param {string} text */
function say(kind, text) {
  state.dataset.kind = kind;
  state.textContent = text;
}

function showPlace() {
  control('place').value = settings.place;
  control('address').value = settings.server;
  control('code').value = settings.codes[settings.place];
  const onServer = settings.place === 'server';
  byId('address').hidden = !onServer;
  for (const help of form.querySelectorAll('[data-place]')) {
    /** @type {HTMLElement} */ (help).hidden = /** @type {HTMLElement} */ (help).dataset.place !== settings.place;
  }
}

/** Takes over what stands in the form. */
function readForm() {
  const code = control('code').value.replace(/\s+/g, '');
  settings.codes[settings.place] = code;
  settings.server = control('address').value.trim();
  if (settings.place === 'server') settings.server = serverAddress(settings.server);
  if (!code) throw new Failure('Enter the code.');
  if (!/^[\x21-\x7e]+$/.test(code)) throw new Failure('This is not a code from HuangNotes. Copy it again.');
  return { place: settings.place, address: settings.place === 'server' ? settings.server : COMPUTER, code };
}

/** @param {boolean} keep  whether to save the settings before trying them */
async function connect(keep) {
  let isKept = false;
  try {
    const to = readForm();
    // Browsers ask only in answer to a click, so nothing may be waited for
    // before this.
    const allowed = await api.permissions.request(permissionFor(to.address));
    showPlace();
    if (!allowed) throw new Failure(`Without this permission the clipper can't reach ${new URL(to.address).host}.`);
    if (keep) await writeSettings(settings);
    isKept = keep;
    say('busy', 'Connecting to HuangNotes');
    await hello(to);
    say('good', `${isKept ? 'Saved. ' : ''}HuangNotes answered and knows the code.`);
  } catch (e) {
    say('bad', `${isKept ? 'Saved. ' : ''}${/** @type {Error} */ (e).message}`);
  }
}

async function showPictures() {
  const allowed = await api.permissions.contains(ALL_SITES);
  allowButton.hidden = allowed;
  byId('allowed').textContent = allowed ? "Allowed. You can take this back on the browser's extensions page." : '';
}

async function showShortcut() {
  const commands = await api.commands.getAll();
  const shortcut = commands.find((/** @type {{ name: string }} */ { name }) => name === '_execute_action')?.shortcut;
  byId('shortcut').textContent = shortcut
    ? `${shortcut} opens the clipper. You can change it on the browser's extensions page, under keyboard shortcuts.`
    : "The clipper has no shortcut. You can set one on the browser's extensions page, under keyboard shortcuts.";
}

form.addEventListener('change', ({ target }) => {
  const { name, value } = /** @type {HTMLInputElement} */ (target);
  if (name !== 'place') return;
  settings.codes[settings.place] = control('code').value;
  settings.server = control('address').value;
  settings.place = value === 'server' ? 'server' : 'computer';
  say('busy', '');
  showPlace();
});
form.addEventListener('submit', (event) => {
  event.preventDefault();
  connect(true);
});
byId('test').addEventListener('click', () => connect(false));
allowButton.addEventListener('click', async () => {
  await api.permissions.request(ALL_SITES);
  await showPictures();
});

showPlace();
showPictures();
showShortcut();
