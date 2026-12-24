<script lang="ts">
  import { call } from '../../lib/api';
  import { noteIcon } from '../../lib/icons';
  import type { Found } from '../../lib/types';
  import ChoiceList from '../../lib/ui/ChoiceList.svelte';
  import { noteDetail, type Choice } from '../Switcher.svelte';

  interface Props {
    title: string;
    action: string;
    without: string[];
    done: (id: string) => unknown;
    onclose: () => void;
  }
  let { title, action, without, done, onclose }: Props = $props();

  let query = $state('');
  let notes = $state.raw<Found[]>([]);

  $effect(() => {
    const text = query;
    void call<Found[]>('search.titles', { query: text, limit: 20 }).then((found) => {
      if (text === query) notes = found.filter((n) => !without.includes(n.id) && !n.path.some((c) => without.includes(c.id)));
    }, () => {});
  });

  const choices = $derived<Choice[]>([
    ...notes.map((note) => ({
      key: note.id,
      label: note.title || 'Untitled',
      detail: noteDetail(note),
      icon: noteIcon(note) ?? 'file-text',
      run: () => done(note.id),
    })),
    // Relations need a note; only moving and placing can use the top level.
    ...(action !== 'Choose' && (!query || 'top level'.includes(query.toLowerCase()))
      ? [{ key: 'root', label: 'Top level', detail: '', icon: 'books', run: () => done('root') }]
      : []),
  ]);
</script>

<ChoiceList
  bind:query
  {choices}
  label="{title}. {action}"
  placeholder="{title} …"
  {onclose}
  onchoose={(choice) => {
    onclose();
    void choice.run(false);
  }}
/>
