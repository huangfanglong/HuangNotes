<script lang="ts">
  import { untrack } from 'svelte';
  import { desktop, importFrom } from '../../lib/api';
  import { library } from '../../lib/state/library.svelte';
  import { attempt } from '../../lib/state/toasts.svelte';
  import { workspace } from '../../lib/state/workspace.svelte';
  import type { ImportReport } from '../../lib/types';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import { plural } from '../../lib/words';

  let { parent, onclose }: { parent: string; onclose: () => void } = $props();

  let asBook = $state(untrack(() => parent === 'root'));
  let busy = $state(false);
  let report = $state.raw<ImportReport | null>(null);

  async function start(what: 'files' | 'folder') {
    busy = true;
    library.importing = 0;
    const result = await attempt(() => importFrom(what, parent, asBook && what === 'files'));
    busy = false;
    if (!result) return;
    if (result.created.length && !result.skipped.length) {
      onclose();
      workspace.open(result.created[0]!);
    } else {
      report = result;
    }
  }
</script>

<Dialog title="Import" {onclose}>
  {#if report}
    <p>{report.notes ? `${plural(report.notes, 'note')} with ${plural(report.words, 'word')} came in.` : 'Nothing was imported.'}</p>
    <p class="quiet">Left out:</p>
    <ul>{#each report.skipped as line (line)}<li>{line}</li>{/each}</ul>
  {:else}
    <p class="quiet" aria-live="polite">
      {busy && library.importing ? `${plural(library.importing, 'note')} so far` : 'Word, EPUB, Markdown, HTML and plain text.'}
    </p>
    <fieldset disabled={busy}>
      <legend class="hidden-label">What it becomes</legend>
      <label>
        <input type="radio" checked={asBook} onchange={() => (asBook = true)} />
        <span><strong>A manuscript</strong><span class="quiet">Each file becomes a book. Its headings become chapters.</span></span>
      </label>
      <label>
        <input type="radio" checked={!asBook} onchange={() => (asBook = false)} />
        <span><strong>Notes</strong><span class="quiet">Each file becomes one note{desktop ? ', and a folder keeps its order and its links' : ''}.</span></span>
      </label>
    </fieldset>
  {/if}
  {#snippet actions()}
    {#if report}
      <Button kind="solid" onclick={onclose}>Done</Button>
    {:else}
      {#if desktop && !asBook}<Button icon="folder-open" {busy} onclick={() => start('folder')}>Choose a folder</Button>{/if}
      <Button kind="solid" icon="file-text" {busy} onclick={() => start('files')}>Choose files</Button>
    {/if}
  {/snippet}
</Dialog>

<style>
  fieldset {
    display: grid;
    gap: 12px;
    margin: 16px 0 0;
    padding: 0;
    border: 0;
  }
  label {
    display: flex;
    align-items: baseline;
    gap: 10px;
  }
  label span {
    display: grid;
  }
  strong {
    font-weight: 600;
  }
  input {
    margin: 0;
    translate: 0 2px;
    accent-color: var(--accent);
  }
  ul {
    margin-top: 6px;
    max-height: 240px;
    overflow-y: auto;
  }
  li {
    padding: 4px 0;
    font-size: var(--t-2);
  }
</style>
