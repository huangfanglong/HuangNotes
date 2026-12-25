<script lang="ts">
  import type { Look } from '../../lib/look';
  import { settings, type Settings } from '../../lib/state/settings.svelte';
  import { attempt } from '../../lib/state/toasts.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import LookFields from '../../lib/ui/LookFields.svelte';
  import Sample from '../../lib/ui/Sample.svelte';
  import Toggle from '../../lib/ui/Toggle.svelte';

  const all = $derived(settings.all);
  let trying = $state.raw<Partial<Look> | null>(null);
  const look = $derived({ ...settings.look(false), ...trying });

  function set({ face, size, leading, measure, justify }: Partial<Look>) {
    if (face) void attempt(() => settings.setFace(face));
    if (size) settings.set('size', size);
    if (leading) settings.set('leading', leading);
    if (measure) settings.set('measure', measure);
    if (justify !== undefined) settings.set('justify', justify);
  }

  const QUOTES: [Settings['quotes'], string][] = [
    ['curly', '“English” and ‘inside’'],
    ['german', '„German“ and ‚inside‘'],
    ['french', '« French » and ‹ inside ›'],
    ['cjk', '「Corner」 and 『inside』'],
    ['straight', '"As typed"'],
  ];
</script>

<div class="rows">
  <Sample {look} />
  <LookFields {look} drawing ontry={(part) => (trying = part)} onset={set}>
    {#snippet paragraphs()}
      <Field label="Paragraphs">
        <select value={all.indent} onchange={(e) => settings.set('indent', e.currentTarget.value as Settings['indent'])}>
          <option value="books">Space between them, indented in books</option>
          <option value="nowhere">Space between them everywhere</option>
          <option value="everywhere">First line indented everywhere</option>
        </select>
      </Field>
    {/snippet}
  </LookFields>
  <p class="prose">
    The typeface goes along to your other devices. Size, spacing and page width stay with this one, because screens differ. A single
    note or a book can be set differently with the button Aa above it.
  </p>

  <h2>While typing</h2>
  <Field label="Quotation marks">
    <select value={all.quotes} onchange={(e) => settings.set('quotes', e.currentTarget.value as Settings['quotes'])}>
      {#each QUOTES as [value, label] (value)}<option {value}>{label}</option>{/each}
    </select>
  </Field>
  <Toggle checked={all.dashes} label="Turn -- into — and ... into …" onchange={(on) => settings.set('dashes', on)} />
  <Toggle checked={all.spelling} label="Check spelling" help="With the dictionaries of your system." onchange={(on) => settings.set('spelling', on)} />
  <Toggle checked={all.dim} label="Dim everything but this paragraph" onchange={(on) => settings.set('dim', on)} />
  <Toggle
    checked={all.typewriter}
    label="Typewriter scrolling"
    help="The page moves, the line you write stays at one height. Always on in focus mode."
    onchange={(on) => settings.set('typewriter', on)}
  />
  <Field label="Words a day" help="Shown next to today's count. Leave it empty for no goal.">
    <input
      type="number"
      min="0"
      step="100"
      value={all.dailyGoal || ''}
      onchange={(e) => settings.set('dailyGoal', Math.max(0, Number(e.currentTarget.value) || 0))}
    />
  </Field>
</div>
