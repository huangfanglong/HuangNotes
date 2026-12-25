<script lang="ts">
  import { flip } from 'svelte/animate';
  import { fly } from 'svelte/transition';
  import { toasts } from '../state/toasts.svelte';
  import Icon from './Icon.svelte';
</script>

<div class="toasts" aria-live="polite" data-over>
  {#each toasts.list as toast (toast.id)}
    <div class={['toast', { bad: toast.bad }]} role={toast.bad ? 'alert' : 'status'} animate:flip={{ duration: 180 }} in:fly={{ y: 10, duration: 180 }}>
      {#if toast.bad}<Icon name="warning" />{/if}
      <span>{toast.text}</span>
      {#if toast.action}
        {const action = $derived(toast.action)}
        <button
          type="button"
          class="action"
          onclick={() => {
            toasts.close(toast.id);
            void action.run();
          }}>{action.label}</button
        >
      {/if}
      <button type="button" class="close" aria-label="Dismiss" onclick={() => toasts.close(toast.id)}><Icon name="x" size={14} /></button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    left: 50%;
    bottom: 44px;
    z-index: 95;
    display: grid;
    justify-items: center;
    gap: 8px;
    translate: -50% 0;
  }
  .toast {
    display: flex;
    align-items: center;
    gap: 12px;
    max-width: min(560px, calc(100vw - 32px));
    padding: 10px 8px 10px 16px;
    border-radius: var(--r-3);
    background: var(--ink);
    color: var(--page);
    box-shadow: var(--shadow);
  }
  .bad {
    background: var(--bad);
  }
  .action {
    flex: none;
    font-weight: 640;
    text-decoration: underline;
    text-underline-offset: 0.2em;
  }
  .close {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    flex: none;
    border-radius: var(--r-2);
    opacity: 0.75;
  }
  .close:hover {
    opacity: 1;
  }
  .toast :focus-visible {
    outline-color: var(--page);
  }
</style>
