<script lang="ts">
  import { ACCENTS, settings, type Settings } from '../../lib/state/settings.svelte';
  import Swatches from '../../lib/ui/Swatches.svelte';

  const THEMES: { value: Settings['theme']; label: string; shows: ('light' | 'dark')[] }[] = [
    { value: 'light', label: 'Light', shows: ['light'] },
    { value: 'dark', label: 'Dark', shows: ['dark'] },
    { value: 'system', label: 'Like the system', shows: ['light', 'dark'] },
  ];
</script>

<div class="rows">
  <fieldset>
    <legend>Theme</legend>
    <div class="themes">
      {#each THEMES as { value, label, shows } (value)}
        <label>
          <input class="hidden-label" type="radio" name="theme" checked={settings.all.theme === value} onchange={() => settings.set('theme', value)} />
          <!-- The window in small: tree, tab and page. -->
          <span class="window">
            {#each shows as theme (theme)}
              <span class="part" data-theme={theme}>
                <span class="tree"><i></i><i class="on"></i><i></i></span>
                <span class="page"><b></b><i></i><i></i><i class="last"></i></span>
              </span>
            {/each}
          </span>
          <span>{label}</span>
        </label>
      {/each}
    </div>
  </fieldset>
  <div>
    <span class="name">Colour</span>
    <p class="prose">For buttons, links and what is selected. The greys take on a trace of it.</p>
    <Swatches label="Colour" kind="accent" names={ACCENTS} value={settings.all.accent} onchoose={(accent) => settings.set('accent', accent)} />
  </div>
</div>

<style>
  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend,
  .name {
    margin-bottom: 10px;
    padding: 0;
    font-size: var(--t-2);
    font-weight: 560;
  }
  .themes {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 14px;
  }
  label {
    display: grid;
    gap: 8px;
    font-size: var(--t-2);
  }
  .window {
    display: flex;
    height: 92px;
    overflow: hidden;
    border-radius: var(--r-2);
    outline: 1px solid var(--line-strong);
  }
  input:checked + .window {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  input:focus-visible + .window {
    outline: 2px solid var(--ink);
    outline-offset: 2px;
  }
  .part {
    display: flex;
    flex: 1;
    min-width: 0;
    padding-top: 9px;
    background: var(--side);
  }
  .tree {
    display: grid;
    flex: 0 0 34%;
    gap: 6px;
    align-content: start;
    padding: 9px 6px;
  }
  .page {
    display: grid;
    flex: 1;
    gap: 6px;
    align-content: start;
    padding: 11px 10px;
    border-top-left-radius: var(--r-1);
    background: var(--page);
  }
  i,
  b {
    height: 4px;
    border-radius: 2px;
    background: var(--line-strong);
  }
  b {
    width: 60%;
    height: 7px;
    margin-bottom: 3px;
    background: var(--ink);
  }
  .on {
    background: var(--ink-3);
  }
  .last {
    width: 70%;
  }
  .prose {
    margin: 4px 0 12px;
  }
</style>
