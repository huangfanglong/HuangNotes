<script lang="ts">
  import type { Choice } from '../../views/Switcher.svelte';
  import { where, type Where } from '../state/workspace.svelte';
  import Icon from './Icon.svelte';
  import { keys } from './tip.svelte';

  interface Props {
    query: string;
    choices: Choice[];
    label: string;
    placeholder: string;
    onclose: () => void;
    onchoose: (choice: Choice, where: Where) => void;
  }
  let { query = $bindable(), choices, label, placeholder, onclose, onchoose }: Props = $props();

  let at = $state(0);
  let list = $state<HTMLElement>();
  const chosen = $derived(choices[at]);

  $effect(() => {
    void query;
    at = 0;
  });
  $effect(() => {
    list?.children[at]?.scrollIntoView({ block: 'nearest' });
  });

  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === 'ArrowDown') at = (at + 1) % Math.max(1, choices.length);
    else if (event.key === 'ArrowUp') at = (at + choices.length - 1) % Math.max(1, choices.length);
    else if (event.key === 'Enter' && chosen) onchoose(chosen, event.ctrlKey || event.metaKey ? 'tab' : 'here');
    else return;
    event.preventDefault();
  }

  const show = (dialog: HTMLDialogElement) => dialog.showModal();
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog {@attach show} aria-label={label} {onclose} onclick={(e) => e.target === e.currentTarget && onclose()}>
  <!-- svelte-ignore a11y_autofocus -->
  <input
    bind:value={query}
    {placeholder}
    autofocus
    role="combobox"
    aria-label={label}
    aria-expanded="true"
    aria-controls="choices"
    aria-activedescendant={chosen ? `choice-${at}` : undefined}
    spellcheck="false"
    autocomplete="off"
    {onkeydown}
  />
  <div id="choices" bind:this={list} class="list" role="listbox" aria-label={label}>
    {#each choices as choice, i (choice.key)}
      <div
        id="choice-{i}"
        role="option"
        tabindex="-1"
        aria-selected={i === at}
        onpointermove={() => (at = i)}
        onclick={(e) => onchoose(choice, where(e))}
      >
        <Icon name={choice.icon} />
        <span class="label">{choice.label}</span>
        <span class="detail">{choice.shortcut ? keys(choice.shortcut) : choice.detail}</span>
      </div>
    {:else}
      <p>No note has that title.</p>
    {/each}
  </div>
</dialog>

<style>
  dialog {
    width: min(620px, calc(100vw - 32px));
    max-height: min(560px, calc(100vh - 120px));
    margin: 11vh auto auto;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    color: var(--ink);
    box-shadow: var(--shadow);
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
  }
  dialog::backdrop {
    background: var(--veil);
  }
  input {
    height: 52px;
    flex: none;
    padding: 0 20px;
    border: 0;
    border-bottom: 1px solid var(--line);
    background: none;
    font-size: var(--t-4);
  }
  input:focus-visible {
    outline: none;
  }
  input::placeholder {
    color: var(--ink-3);
  }
  .list {
    overflow-y: auto;
    padding: 6px;
  }
  [role='option'] {
    display: flex;
    align-items: center;
    gap: 11px;
    min-height: 37px;
    padding: 4px 13px;
    border-radius: var(--r-2);
  }
  [role='option'] :global(svg) {
    color: var(--ink-2);
  }
  [aria-selected='true'] {
    background: var(--tint);
  }
  .label {
    flex: none;
    max-width: 62%;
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
    font-size: var(--t-2);
    color: var(--ink-3);
  }
  p {
    padding: 14px;
    color: var(--ink-3);
  }
</style>
