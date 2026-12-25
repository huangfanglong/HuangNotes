<script lang="ts">
  import { call } from '../../lib/api';
  import { library } from '../../lib/state/library.svelte';
  import { CLOTHS, type Cloth } from '../../lib/state/settings.svelte';
  import { attempt } from '../../lib/state/toasts.svelte';
  import { workspace } from '../../lib/state/workspace.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Swatches from '../../lib/ui/Swatches.svelte';
  import Toggle from '../../lib/ui/Toggle.svelte';

  let { parent, after, onclose }: { parent: string; after?: string; onclose: () => void } = $props();

  // A colour that no book has yet makes the new one easy to tell apart.
  const taken = new Set((library.children.get('root') ?? []).map((row) => row.color));
  let cloth = $state<Cloth>((Object.keys(CLOTHS) as Cloth[]).find((c) => !taken.has(c)) ?? 'slate');
  let title = $state('');
  let author = $state('');
  let shelf = $state(true);
  let busy = $state(false);

  void call<string | null>('setting.get', { key: 'author' }).then((name) => (author ||= name ?? ''), () => {});

  async function create(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    await attempt(async () => {
      const name = author.trim();
      if (name) await call('setting.set', { key: 'author', value: name });
      const book = await library.create(parent, 'book', title.trim() || 'Untitled book', {
        place: after ? { after } : 'last',
        meta: { color: cloth, ...(name && { author: name }) },
      });
      const first = await library.create(book, 'text', 'Chapter 1');
      if (shelf) {
        const notes = await library.create(book, 'text', 'Story notes', { meta: { include: false, icon: 'archive' } });
        await library.create(notes, 'text', 'People', { meta: { icon: 'users' } });
        await library.create(notes, 'text', 'Places', { meta: { icon: 'map-pin' } });
        await library.create(notes, 'text', 'Research', { meta: { icon: 'lightbulb' } });
      }
      await library.load([parent, book]);
      onclose();
      workspace.open(first);
    });
    busy = false;
  }
</script>

<Dialog title="New book" {onclose}>
  <form id="new-book" onsubmit={create}>
    <!-- svelte-ignore a11y_autofocus -->
    <Field label="Title" help="A working title is fine."><input bind:value={title} autofocus /></Field>
    <Field label="Author"><input bind:value={author} /></Field>
    <div>
      <span class="name">Cover</span>
      <Swatches label="Colour of the cover" kind="cloth" names={CLOTHS} value={cloth} onchoose={(c) => (cloth = c)} />
    </div>
    <Toggle checked={shelf} label="Add notes for people, places and research" help="They stay out of the manuscript." onchange={(on) => (shelf = on)} />
  </form>
  {#snippet actions()}
    <Button onclick={onclose}>Cancel</Button>
    <Button kind="solid" type="submit" form="new-book" {busy}>Create</Button>
  {/snippet}
</Dialog>

<style>
  form {
    display: grid;
    gap: 16px;
  }
  .name {
    display: block;
    margin-bottom: 7px;
    font-size: var(--t-2);
    font-weight: 560;
  }
</style>
