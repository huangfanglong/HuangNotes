<script lang="ts">
  import Icon from '../ui/Icon.svelte';
  import { choose, suggestions } from './suggest.svelte';

  function follow(element: HTMLElement) {
    $effect(() => {
      element.children[suggestions.at]?.scrollIntoView({ block: 'nearest' });
    });
  }
</script>

{#if suggestions.open && (suggestions.options.length || suggestions.empty)}
  <div
    class="list"
    role="listbox"
    aria-label="Suggestions"
    style:left="{suggestions.x}px"
    style:top={suggestions.below ? `${suggestions.y}px` : undefined}
    style:bottom={suggestions.below ? undefined : `${innerHeight - suggestions.y}px`}
    {@attach follow}
  >
    {#each suggestions.options as option, i (option.key)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class="option"
        role="option"
        tabindex="-1"
        aria-selected={i === suggestions.at}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => choose(i)}
        onpointermove={() => (suggestions.at = i)}
      >
        {#if option.icon}<Icon name={option.icon} />{/if}
        <span class="label">{option.label}</span>
        {#if option.detail}<span class="detail">{option.detail}</span>{/if}
      </div>
    {:else}
      <p>{suggestions.empty}</p>
    {/each}
  </div>
{/if}

<style>
  .list {
    position: fixed;
    z-index: 60;
    width: 330px;
    max-height: 312px;
    overflow-y: auto;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    box-shadow: var(--shadow);
  }
  .option {
    display: flex;
    align-items: center;
    gap: 9px;
    min-height: 33px;
    padding: 4px 9px;
    border-radius: var(--r-2);
    color: var(--ink);
  }
  .option :global(svg) {
    color: var(--ink-2);
  }
  .option[aria-selected='true'] {
    background: var(--tint);
  }
  .label {
    flex: none;
    max-width: 210px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .detail {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: right;
    font-size: var(--t-1);
    color: var(--ink-3);
  }
  p {
    padding: 8px 10px;
    color: var(--ink-3);
  }
</style>
