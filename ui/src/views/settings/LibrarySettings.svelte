<script lang="ts">
  import { call } from '../../lib/api';
  import { attempt } from '../../lib/state/toasts.svelte';
  import type { LibraryInfo } from '../../lib/types';
  import Field from '../../lib/ui/Field.svelte';
  import { bytes, number } from '../../lib/words';

  let info = $state.raw<LibraryInfo | null>(null);
  let backups = $state(7);
  void attempt(() => call<LibraryInfo>('library.info')).then((found) => found && (info = found));
  void attempt(() => call<number | null>('local.get', { key: 'backups' })).then((n) => (backups = n ?? 7));
</script>

{#if info}
  <div class="rows">
    <dl>
      <dt>Notes</dt>
      <dd class="numeral">{number(info.notes)}</dd>
      <dt>Words</dt>
      <dd class="numeral">{number(info.words)}</dd>
      <dt>Pictures, video and sound</dt>
      <dd class="numeral">{number(info.files)}, {bytes(info.fileBytes)}</dd>
      <dt>Folder</dt>
      <dd class="path">{info.folder}</dd>
      <dt>Version</dt>
      <dd>{info.version}</dd>
    </dl>
    <h2>Backups</h2>
    <p class="prose">
      Once a day a copy of all notes and their history goes to the backups folder inside the library folder. Pictures and videos aren't
      copied, but those that no note shows any more stay in the library folder for another 30 days.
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
