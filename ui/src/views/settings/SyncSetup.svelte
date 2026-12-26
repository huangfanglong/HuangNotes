<script lang="ts" module>
  import { desktop } from '../../lib/api';

  type Kind = 'onedrive' | 'telegram' | 'mail' | 'server' | 'folder' | 'hub';

  export const PLACES: { kind: Kind; label: string; icon: string; text: string; here: boolean }[] = [
    {
      kind: 'onedrive',
      label: 'OneDrive',
      icon: 'cloud',
      text: 'The OneDrive folder of this computer. A free account has 5 GB.',
      here: desktop,
    },
    {
      kind: 'telegram',
      label: 'Telegram',
      icon: 'paper-plane-tilt',
      text: 'A private channel in your own account. No size limit.',
      here: true,
    },
    {
      kind: 'mail',
      label: 'Proton Mail',
      icon: 'envelope-simple',
      text: 'A folder in your mailbox, through Proton Mail Bridge. Needs a paid Proton plan.',
      here: true,
    },
    { kind: 'server', label: 'HuangNotes server', icon: 'hard-drives', text: 'A server you run yourself.', here: desktop },
    { kind: 'hub', label: 'This server', icon: 'hard-drives', text: 'Keeps this library level with the desktop apps that sync here.', here: !desktop },
    {
      kind: 'folder',
      label: 'Folder',
      icon: 'folder-open',
      text: 'Any other that a program carries between your devices, such as Proton Drive or Syncthing.',
      here: desktop,
    },
  ];
</script>

<script lang="ts">
  import { call, chooseFolder, openOutside, reason } from '../../lib/api';
  import { library } from '../../lib/state/library.svelte';
  import { dayOf } from '../../lib/time';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import TelegramSignIn from './TelegramSignIn.svelte';

  let { onconnected, onclose, cancel }: { onconnected: () => void; onclose: () => void; cancel: boolean } = $props();

  let kind = $state<Kind | null>(null);
  /** What is in the chosen place. `folder` is set if the app chose it, `waits` if nothing goes on from there now. */
  let there = $state.raw<{ libraries: number[]; known: boolean; folder: string | null; waits: string | null } | null>(null);
  /** More than one OneDrive on this computer. */
  let accounts = $state.raw<{ name: string; path: string }[] | null>(null);
  let fresh = $state(false);
  let busy = $state(false);
  let problem = $state<string | null>(null);

  let mail = $state({ host: '127.0.0.1', port: 1143, security: 'StartTls', user: '', password: '' });
  let other = $state(false);
  let url = $state('https://');
  let token = $state('');
  let passphrase = $state('');
  let again = $state('');

  const once: Kind[] = ['onedrive', 'telegram'];
  const places = $derived(PLACES.filter((p) => p.here && !(once.includes(p.kind) && library.remotes.some((r) => r.kind === p.kind))));
  const joining = $derived(there !== null && !there.known && there.libraries.length > 0 && !fresh);
  const making = $derived(there !== null && !there.known && !joining);
  /** The files of another device may still be on their way. */
  const carried = $derived(kind === 'onedrive' || kind === 'folder');

  async function run(work: () => Promise<void>) {
    busy = true;
    problem = null;
    try {
      await work();
    } catch (e) {
      problem = reason(e);
    }
    busy = false;
  }

  const prepare = (fields: object) =>
    run(async () => {
      const found = await call<NonNullable<typeof there> & { accounts?: typeof accounts }>('sync.prepare', { kind, ...fields });
      accounts = found.accounts ?? null;
      there = accounts ? null : found;
    });

  async function pick(next: Kind) {
    problem = null;
    kind = next;
    if (next === 'hub' || next === 'onedrive') await prepare({});
    if (next === 'folder') {
      const path = await chooseFolder();
      if (path) await prepare({ path });
      else kind = null;
    }
  }

  function connect(event: SubmitEvent) {
    event.preventDefault();
    if (making && passphrase !== again) {
      problem = 'The two passphrases differ.';
      return;
    }
    void run(async () => {
      await call('sync.connect', { passphrase, new: !joining });
      passphrase = again = '';
      onconnected();
    });
  }

  function back() {
    problem = null;
    there = accounts = null;
    fresh = false;
    kind = null;
  }
</script>

{#if !kind}
  <p class="prose">
    Choose where your notes meet. They are encrypted on this device first, so the place that stores them can't read them.
  </p>
  <ul>
    {#each places as place (place.kind)}
      <li>
        <button type="button" onclick={() => pick(place.kind)}>
          <Icon name={place.icon} size={22} />
          <span><strong>{place.label}</strong><span>{place.text}</span></span>
          <Icon name="caret-right" size={16} />
        </button>
      </li>
    {/each}
  </ul>
  {#if cancel}<div class="buttons"><Button onclick={onclose}>Cancel</Button></div>{/if}
{:else if there}
  <form onsubmit={connect}>
    {#if there.folder}<p class="prose">Your notes will be stored in <span class="path">{there.folder}</span>.</p>{/if}
    {#if there.waits}<p class="problem" role="alert">{there.waits}</p>{/if}
    {#if making && carried && !there.libraries.length}
      <p class="prose">
        There is nothing from HuangNotes there yet. If another computer syncs there already, wait until its files have arrived
        here, then go back and choose this place again.
      </p>
    {/if}
    {#if there.known}
      <p class="prose">Enter the sync passphrase this library already has.</p>
      <Field label="Sync passphrase"><input type="password" bind:value={passphrase} required autocomplete="current-password" /></Field>
    {:else if joining}
      <p class="prose">
        There is a HuangNotes library here, stored since {dayOf(there.libraries[0]!)}. Enter its passphrase to open it on this device.
        Notes that are already here are added to it.
      </p>
      <Field label="Sync passphrase"><input type="password" bind:value={passphrase} required autocomplete="current-password" /></Field>
      <button type="button" class="link" onclick={() => (fresh = true)}>Store this device's library separately instead</button>
    {:else}
      <p class="prose">
        Choose a passphrase. You will enter it once on each new device. Without it nobody can read what is stored, and nobody can
        recover it for you, so write it down.
      </p>
      <Field label="Sync passphrase" help="At least 10 characters. A few random words work well.">
        <input type="password" bind:value={passphrase} minlength="10" required autocomplete="new-password" />
      </Field>
      <Field label="Type it again"><input type="password" bind:value={again} required autocomplete="new-password" /></Field>
    {/if}
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    <div class="buttons">
      <Button onclick={back}>Back</Button>
      <Button kind="solid" type="submit" {busy}>{joining ? 'Open the library' : 'Connect'}</Button>
    </div>
  </form>
{:else if accounts}
  <p class="prose">Which OneDrive should your notes go to?</p>
  <ul>
    {#each accounts as { name, path } (path)}
      <li>
        <button type="button" onclick={() => prepare({ path })}>
          <Icon name="cloud" size={22} />
          <span><strong>{name}</strong>{#if name !== path}<span>{path}</span>{/if}</span>
          <Icon name="caret-right" size={16} />
        </button>
      </li>
    {/each}
  </ul>
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  <div class="buttons"><Button onclick={back}>Back</Button></div>
{:else if kind === 'telegram'}
  <TelegramSignIn ondone={() => prepare({})} onback={back} {problem} finishing={busy} />
{:else if kind === 'mail'}
  <form
    onsubmit={(e) => {
      e.preventDefault();
      void prepare({ ...mail, folder: null, certificate: null });
    }}
  >
    <p class="prose">
      Other programs reach Proton Mail only through Proton Mail Bridge, on a computer where Bridge is running. Start it, open your
      account there, and copy the user name and password it shows for IMAP. That is not your Proton password.
    </p>
    <Field label="User name"><input bind:value={mail.user} required autocomplete="off" spellcheck="false" /></Field>
    <Field label="Password from Bridge"><input type="password" bind:value={mail.password} required autocomplete="off" /></Field>
    {#if other}
      <div class="pair">
        <Field label="IMAP server"><input bind:value={mail.host} required spellcheck="false" /></Field>
        <Field label="Port"><input type="number" bind:value={mail.port} min="1" max="65535" required /></Field>
      </div>
      <Field label="Encryption">
        <select bind:value={mail.security}>
          <option value="StartTls">STARTTLS</option>
          <option value="Tls">TLS</option>
        </select>
      </Field>
    {:else}
      <button type="button" class="link" onclick={() => (other = true)}>Another port or mail provider</button>
    {/if}
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    <div class="buttons">
      <Button onclick={back}>Back</Button>
      <Button kind="solid" type="submit" {busy}>Sign in</Button>
    </div>
    <p class="prose">
      The messages count towards your Proton storage and also show up under All Mail. Deleting them there deletes them from sync.
      <button type="button" class="link" onclick={() => openOutside('https://proton.me/mail/bridge')}>About Proton Mail Bridge</button>
    </p>
  </form>
{:else if kind === 'server'}
  <form
    onsubmit={(e) => {
      e.preventDefault();
      void prepare({ url, token });
    }}
  >
    <Field label="Address"><input bind:value={url} required spellcheck="false" inputmode="url" /></Field>
    <Field label="Device token" help="Made on the server under Settings, Devices, or with huangnotes-server device add.">
      <input bind:value={token} required spellcheck="false" autocomplete="off" />
    </Field>
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    <div class="buttons">
      <Button onclick={back}>Back</Button>
      <Button kind="solid" type="submit" {busy}>Next</Button>
    </div>
  </form>
{:else}
  {#if problem}
    <p class="problem" role="alert">{problem}</p>
    <div class="buttons"><Button onclick={back}>Back</Button></div>
  {:else}
    <p class="prose">Looking what is there.</p>
  {/if}
{/if}

<style>
  ul {
    border-top: 1px solid var(--line);
  }
  li {
    border-bottom: 1px solid var(--line);
  }
  li button {
    display: flex;
    align-items: center;
    gap: 16px;
    width: 100%;
    padding: 14px 8px;
    text-align: left;
  }
  li button:hover {
    background: var(--panel);
  }
  li button > span {
    display: grid;
    flex: 1;
    gap: 1px;
  }
  li button span span {
    color: var(--ink-2);
    text-wrap: pretty;
  }
  li :global(svg) {
    color: var(--ink-2);
  }
  form {
    display: grid;
    gap: 16px;
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 110px;
    gap: 12px;
  }
  .link {
    justify-self: start;
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 0.18em;
  }
  .path {
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .problem {
    max-width: 60ch;
    color: var(--bad);
  }
</style>
