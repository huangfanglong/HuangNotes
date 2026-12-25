<script lang="ts">
  import { FACES, settings, type Face, type Settings } from '../../lib/state/settings.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Toggle from '../../lib/ui/Toggle.svelte';

  const all = $derived(settings.all);
  const QUOTES: [Settings['quotes'], string][] = [
    ['curly', '“English” and ‘inside’'],
    ['german', '„German“ and ‚inside‘'],
    ['french', '« French » and ‹ inside ›'],
    ['cjk', '「Corner」 and 『inside』'],
    ['straight', '"As typed"'],
  ];
</script>

<div class="rows">
  <div class="sample manuscript" data-paragraphs={settings.paragraphs(false)} data-justify={all.justify} lang="en">
    <p>The ferry left without her. She stood on the wet boards and counted the lamps along the far shore, eleven, twelve, until the fog took them one by one.</p>
    <p>“You could have waited,” she told the water. Đêm ấy trời đổ mưa. 雨下了一夜。</p>
  </div>

  <Field label="Typeface">
    <select value={all.face} onchange={(e) => settings.set('face', e.currentTarget.value as Face)}>
      {#each Object.entries(FACES) as [value, { name }] (value)}<option {value}>{name}</option>{/each}
    </select>
  </Field>
  <label class="range">
    <span>Size</span>
    <input type="range" min="13" max="32" value={all.size} oninput={(e) => settings.set('size', Number(e.currentTarget.value))} />
    <output class="numeral">{all.size}</output>
  </label>
  <label class="range">
    <span>Space between lines</span>
    <input type="range" min="1.3" max="2.2" step="0.05" value={all.leading} oninput={(e) => settings.set('leading', Number(e.currentTarget.value))} />
    <output class="numeral">{all.leading.toFixed(2)}</output>
  </label>
  <label class="range">
    <span>Characters in a line</span>
    <input type="range" min="45" max="95" value={all.measure} oninput={(e) => settings.set('measure', Number(e.currentTarget.value))} />
    <output class="numeral">{all.measure}</output>
  </label>
  <Field label="Paragraphs">
    <select value={all.indent} onchange={(e) => settings.set('indent', e.currentTarget.value as Settings['indent'])}>
      <option value="books">Space between them, indented in books</option>
      <option value="nowhere">Space between them everywhere</option>
      <option value="everywhere">First line indented everywhere</option>
    </select>
  </Field>
  <Toggle checked={all.justify} label="Straight right edge" onchange={(on) => settings.set('justify', on)} />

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

<style>
  .sample {
    padding: 20px 24px;
    border: 1px solid var(--line);
    border-radius: var(--r-2);
    container-type: normal;
    overflow: hidden;
  }
  .range {
    display: grid;
    grid-template-columns: 150px 1fr 40px;
    align-items: center;
    gap: 14px;
  }
  .range span {
    font-size: var(--t-2);
    font-weight: 560;
  }
  .range input {
    accent-color: var(--accent);
  }
  output {
    text-align: right;
    color: var(--ink-2);
  }
</style>
