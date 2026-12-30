<script lang="ts">
  import { untrack } from 'svelte';
  import { exportNote } from '../../lib/api';
  import { library } from '../../lib/state/library.svelte';
  import { sessions } from '../../lib/state/session.svelte';
  import { attempt, toasts } from '../../lib/state/toasts.svelte';
  import { workspace } from '../../lib/state/workspace.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import { agreed } from '../../lib/underway';

  let { id, onclose }: { id: string; onclose: () => void } = $props();
  let busy = $state<string | null>(null);

  const book = untrack(() => (sessions.get(id)?.note ?? library.find(id))?.kind === 'book');
  const EPUB = ['epub', 'E-book', 'EPUB with cover, pictures, animations and video. For readers, shops and phones.'];
  const FORMATS = [
    ...(book ? [EPUB] : []),
    ['docx', 'Word', book ? 'Laid out like a printed book.' : 'A document to edit or to send.'],
    ...(book ? [['manuscript', 'Word, for submission', 'Double spaced, with a header on every page, the way agents and publishers ask for it.']] : []),
    ['pdf', 'PDF or paper', 'Opens the reading view, from where you print or save a PDF.'],
    ['html', 'Web page', 'One file with everything in it.'],
    ['markdown', 'Markdown', 'Plain files that any editor opens, with a folder for the pictures.'],
    ['text', 'Plain text', 'Only the words.'],
    ...(book ? [] : [EPUB]),
  ] as [format: string, name: string, text: string][];

  async function run(format: string) {
    busy = format;
    await sessions.flushAll();
    if (format === 'pdf') {
      onclose();
      workspace.show({ name: 'read', id });
      return;
    }
    const done = await attempt(async () => (await agreed(id, 'Export')) && exportNote(id, format));
    busy = null;
    if (done) {
      onclose();
      toasts.show('Exported.');
    }
  }
</script>

<Dialog title="Export" width={500} {onclose}>
  <ul>
    {#each FORMATS as [format, name, text] (format)}
      <li>
        <button type="button" disabled={busy !== null} aria-busy={busy === format} onclick={() => run(format)}>
          <strong>{name}</strong><span>{text}</span>
        </button>
      </li>
    {/each}
  </ul>
</Dialog>

<style>
  ul {
    margin: 0 -10px;
  }
  button {
    display: grid;
    width: 100%;
    padding: 9px 12px;
    border-radius: var(--r-2);
    text-align: left;
  }
  button:hover:not(:disabled) {
    background: var(--tint);
  }
  button:disabled:not([aria-busy='true']) {
    opacity: 0.5;
  }
  strong {
    font-weight: 600;
  }
  span {
    color: var(--ink-2);
    text-wrap: pretty;
  }
</style>
