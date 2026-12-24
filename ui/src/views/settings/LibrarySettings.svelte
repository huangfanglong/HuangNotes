<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { call, desktop, saveBackup } from '../../lib/api';
  import { attempt, toasts } from '../../lib/state/toasts.svelte';
  import type { LibraryInfo } from '../../lib/types';
  import Button from '../../lib/ui/Button.svelte';
  import { ask } from '../../lib/ui/dialogs.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import { number } from '../../lib/words';

  let info = $state.raw<LibraryInfo | null>(null);
  let backups = $state(7);
  void attempt(() => call<LibraryInfo>('library.info')).then((found) => found && (info = found));
  void attempt(() => call<number | null>('local.get', { key: 'backups' })).then((n) => (backups = n ?? 7));

  const size = (bytes: number) =>
    bytes < 1e6 ? `${Math.ceil(bytes / 1e3)} KB` : bytes < 1e9 ? `${(bytes / 1e6).toFixed(1)} MB` : `${(bytes / 1e9).toFixed(2)} GB`;

  const reveal = () => attempt(() => invoke('open_folder'));

  async function backup() {
    if (await attempt(saveBackup)) toasts.show('The backup is written.');
  }
</script>

{#if info}
  <div class="rows">
    <dl>
      <dt>Notes</dt>
      <dd class="numeral">{number(info.notes)}</dd>
      <dt>Words</dt>
      <dd class="numeral">{number(info.words)}</dd>
      <dt>Pictures, video and sound</dt>
      <dd class="numeral">{number(info.files)}, {size(info.fileBytes)}</dd>
      <dt>Folder</dt>
      <dd class="path">{info.folder}</dd>
      <dt>Version</dt>
      <dd>{info.version}</dd>
    </dl>
    {#if desktop}
      <div class="buttons">
        <Button icon="folder-open" onclick={reveal}>Open the folder</Button>
        <Button icon="download-simple" onclick={() => ask.importFiles()}>Import</Button>
      </div>
    {/if}
    <h2>Backups</h2>
    <p class="prose">
      Once a day a copy of all notes and their history goes to the backups folder inside the library folder. Pictures and videos aren't
      copied: HuangNotes never changes or deletes one on its own.
    </p>
    <Field label="Daily copies to keep">
      <select
        value={String(backups)}
        onchange={(e) => {
          backups = Number(e.currentTarget.value);
          void attempt(() => call('local.set', { key: 'backups', value: backups }));
        }}
      >
        <option value="3">3</option>
        <option value="7">7</option>
        <option value="30">30</option>
        <option value="0">None</option>
      </select>
    </Field>
    {#if desktop}<div class="buttons"><Button icon="download-simple" onclick={backup}>Save a copy elsewhere</Button></div>{/if}
    {#if !info.keychain}
      <p class="prose">
        This system has no credential store that HuangNotes can use. Sign-ins are encrypted, but their key is in a file next to them.
      </p>
    {/if}
  </div>
{/if}

<style>
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 7px 24px;
  }
  dt {
    color: var(--ink-3);
  }
  .path {
    overflow-wrap: anywhere;
    user-select: text;
  }
</style>
