<script lang="ts" module>
  import type { Where } from '../lib/state/workspace.svelte';
  import type { Found } from '../lib/types';

  export interface Choice {
    key: string;
    label: string;
    detail: string;
    icon: string;
    shortcut?: string;
    run: (where: Where) => unknown;
  }

  export function noteDetail(note: Found): string {
    return note.path.map((c) => c.title || 'Protected note').join(' / ');
  }
</script>

<script lang="ts">
  import { call } from '../lib/api';
  import { commands } from '../lib/commands';
  import { listIcon } from '../lib/icons';
  import { library } from '../lib/state/library.svelte';
  import { attempt } from '../lib/state/toasts.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import ChoiceList from '../lib/ui/ChoiceList.svelte';

  let query = $state('');
  let notes = $state.raw<Found[]>([]);

  $effect(() => {
    if (!workspace.switcher) {
      query = '';
      return;
    }
    const text = query;
    void call<Found[]>('search.titles', { query: text, limit: 12 })
      .then((found) => {
        if (text === query) notes = found.filter((note) => text || note.id !== workspace.noteId);
      })
      .catch(() => (notes = []));
  });

  const choices = $derived.by<Choice[]>(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    const fits = (text: string) => words.every((w) => text.toLowerCase().includes(w));
    // What a command is called counts for more than its hidden keywords.
    const possible = words.length ? commands.filter((c) => c.when?.() ?? true) : [];
    const named = possible.filter((c) => fits(c.label));
    const related = possible.filter((c) => !named.includes(c) && fits(`${c.label} ${c.words ?? ''}`));
    const actions = [...named, ...related].slice(0, 6);
    const title = query.trim();
    return [
      ...notes.map((note) => ({
        key: note.id,
        label: note.title || 'Untitled',
        detail: noteDetail(note),
        icon: listIcon(note),
        run: (where: Where) => workspace.open(note.id, { where }),
      })),
      ...actions.map((c) => ({ key: c.label, label: c.label, detail: '', icon: c.icon, shortcut: c.shortcut, run: () => c.run() })),
      ...(title
        ? [
            {
              key: 'new',
              label: `New note “${title}”`,
              detail: 'At the top level',
              icon: 'plus',
              run: () => attempt(async () => workspace.open(await library.create('root', 'text', title))),
            },
          ]
        : []),
    ];
  });

  function close() {
    workspace.switcher = false;
  }
</script>

{#if workspace.switcher}
  <ChoiceList
    bind:query
    {choices}
    label="Go to a note or run a command"
    placeholder="Title of a note, or what you want to do"
    onclose={close}
    onchoose={(choice, where) => {
      close();
      void choice.run(where);
    }}
  />
{/if}
