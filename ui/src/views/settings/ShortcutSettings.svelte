<script lang="ts">
  import { commands } from '../../lib/commands';
  import { keys } from '../../lib/ui/tip.svelte';

  const general = commands.filter((c) => c.shortcut).map((c) => [c.label, c.shortcut!] as const);
  const text = [
    ['Bold', 'Mod+B'],
    ['Italic', 'Mod+I'],
    ['Underline', 'Mod+U'],
    ['Strike through', 'Mod+Shift+S'],
    ['Marker', 'Mod+Shift+H'],
    ['Comment', 'Mod+Alt+M'],
    ['Find in this note', 'Mod+F'],
    ['Undo', 'Mod+Z'],
    ['Redo', 'Mod+Y'],
    ['Open a link in the text', 'Mod+Click'],
  ] as const;
  const typed = [
    ['/', 'Insert a scene break, picture, table, footnote and more'],
    ['@', 'Link a person, a place or any other note'],
    ['---', 'Scene break, on a line of its own'],
    ['#, ##, ###', 'Heading, followed by a space'],
    ['>', 'Quotation, followed by a space'],
    ['- or 1.', 'List, followed by a space'],
    ['**bold**, *italic*', 'As in Markdown'],
  ] as const;
</script>

{#snippet table(title: string, rows: readonly (readonly [string, string])[])}
  <h2>{title}</h2>
  <dl>
    {#each rows as [label, shortcut] (label)}
      <dt>{label}</dt>
      <dd>{keys(shortcut).replace('ArrowLeft', '←').replace('ArrowRight', '→')}</dd>
    {/each}
  </dl>
{/snippet}

<div class="rows">
  {@render table('Everywhere', general)}
  {@render table('In a text', text)}
  <h2>Typed in a text</h2>
  <dl class="typed">
    {#each typed as [what, does] (what)}
      <dt><code>{what}</code></dt>
      <dd>{does}</dd>
    {/each}
  </dl>
</div>

<style>
  dl {
    display: grid;
    grid-template-columns: 1fr auto;
    row-gap: 1px;
  }
  dt,
  dd {
    padding: 6px 0;
    border-bottom: 1px solid var(--line);
  }
  dd {
    color: var(--ink-2);
    text-align: right;
  }
  .typed {
    grid-template-columns: 170px 1fr;
  }
  .typed dd {
    text-align: left;
  }
  code {
    font: var(--t-2) var(--mono);
  }
  h2:first-child {
    margin-top: 0 !important;
  }
</style>
