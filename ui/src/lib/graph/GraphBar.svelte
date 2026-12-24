<!-- What the graph shows: how many steps away, and whether the tree counts. -->
<script lang="ts">
  import { tip } from '../ui/tip.svelte';
  import Bar from './board/Bar.svelte';

  let { steps = $bindable(), tree = $bindable() }: { steps: number; tree: boolean } = $props();
  const name = $props.id();
</script>

<Bar label="What is shown">
  <div role="radiogroup" aria-label="Steps away from the note">
    <span aria-hidden="true">Steps</span>
    {#each [1, 2, 3, 4] as number (number)}
      <label class="numeral"><input type="radio" {name} value={number} bind:group={steps} />{number}</label>
    {/each}
  </div>
  <hr />
  <label class="tree" {@attach tip('Also shows which notes hold which')}><input type="checkbox" bind:checked={tree} />Tree</label>
</Bar>

<style>
  div {
    display: flex;
    align-items: center;
    padding-left: 9px;
  }
  span {
    margin-right: 6px;
    font-size: var(--t-2);
    color: var(--ink-3);
  }
  label {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    min-width: 28px;
    height: 30px;
    border-radius: var(--r-2);
    font-size: var(--t-2);
    color: var(--ink-2);
  }
  label:hover {
    background: var(--well);
    color: var(--ink);
  }
  label:has(:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: -1px;
  }
  div label:has(:checked) {
    background: var(--tint);
    color: var(--accent);
    font-weight: 600;
  }
  [type='radio'] {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
  .tree {
    padding: 0 10px 0 8px;
  }
  [type='checkbox'] {
    width: 14px;
    height: 14px;
    margin: 0;
    outline: none;
    accent-color: var(--accent);
  }
</style>
