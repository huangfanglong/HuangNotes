<script lang="ts">
  import type { Snippet } from 'svelte';
  import IconButton from './IconButton.svelte';

  interface Props {
    title: string;
    width?: number;
    onclose: () => void;
    children: Snippet;
    actions?: Snippet;
  }
  let { title, width = 460, onclose, children, actions }: Props = $props();

  function open(dialog: HTMLDialogElement) {
    const before = document.activeElement as HTMLElement | null;
    dialog.showModal();
    return () => before?.focus?.();
  }

  // A press that starts inside and ends outside, as when selecting text, must
  // not close the dialog.
  let pressedOutside = false;
</script>

<dialog
  {@attach open}
  aria-label={title}
  style:max-width="{width}px"
  onclose={onclose}
  onpointerdown={(e) => (pressedOutside = e.target === e.currentTarget)}
  onclick={(e) => pressedOutside && e.target === e.currentTarget && onclose()}
>
  <div class="sheet">
    <header>
      <h2>{title}</h2>
      <IconButton icon="x" label="Close" onclick={onclose} />
    </header>
    <div class="body">{@render children()}</div>
    {#if actions}<footer>{@render actions()}</footer>{/if}
  </div>
</dialog>

<style>
  dialog {
    width: calc(100vw - 32px);
    max-height: calc(100vh - 64px);
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    color: var(--ink);
    box-shadow: var(--shadow);
  }
  dialog[open] {
    animation: rise var(--calm) var(--ease);
  }
  dialog::backdrop {
    background: var(--veil);
  }
  @keyframes rise {
    from {
      opacity: 0;
      translate: 0 8px;
    }
  }
  .sheet {
    display: flex;
    flex-direction: column;
    max-height: calc(100vh - 66px);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 16px 14px 4px 22px;
  }
  h2 {
    font-size: var(--t-5);
  }
  .body {
    overflow-y: auto;
    padding: 8px 22px 20px;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 22px;
    border-top: 1px solid var(--line);
  }
</style>
