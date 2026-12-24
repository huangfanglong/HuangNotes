<script lang="ts">
  import { ACCENTS, settings, type Settings } from '../../lib/state/settings.svelte';
  import Swatches from '../../lib/ui/Swatches.svelte';

  const THEMES: [Settings['theme'], string][] = [
    ['system', 'Like the system'],
    ['light', 'Light'],
    ['dark', 'Dark'],
  ];
</script>

<div class="rows">
  <fieldset>
    <legend>Brightness</legend>
    {#each THEMES as [value, label] (value)}
      <label><input type="radio" name="theme" checked={settings.all.theme === value} onchange={() => settings.set('theme', value)} /> {label}</label>
    {/each}
  </fieldset>
  <div>
    <span class="name">Colour</span>
    <p class="prose">For buttons, links and what is selected. The greys take on a trace of it.</p>
    <Swatches label="Colour" kind="accent" names={ACCENTS} value={settings.all.accent} onchoose={(accent) => settings.set('accent', accent)} />
  </div>
</div>

<style>
  fieldset {
    display: grid;
    gap: 9px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend,
  .name {
    margin-bottom: 8px;
    padding: 0;
    font-size: var(--t-2);
    font-weight: 560;
  }
  label {
    display: flex;
    align-items: center;
    gap: 9px;
  }
  input {
    margin: 0;
    accent-color: var(--accent);
  }
  .prose {
    margin: 4px 0 12px;
  }
</style>
