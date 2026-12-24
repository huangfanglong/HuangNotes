<script lang="ts">
  import { call, mediaUrl } from '../api';
  import type { DocNode, Note } from '../types';
  import Icon from '../ui/Icon.svelte';
  import { keys } from '../ui/tip.svelte';
  import { floatBy } from './float';

  let { root, onfollow }: { root: HTMLElement | null; onfollow: (href: string, beside: boolean) => void } = $props();

  let shown = $state.raw<{ link: HTMLAnchorElement; note: Note | null; opening: string } | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;

  /** The first lines of a text. */
  function opening(doc: DocNode | null): string {
    let out = '';
    const walk = (node: DocNode) => {
      if (out.length > 260) return;
      if (node.text) out += node.text;
      node.content?.forEach(walk);
      if (node.type === 'paragraph') out += ' ';
    };
    if (doc) walk(doc);
    return out.trim().slice(0, 240);
  }

  async function show(link: HTMLAnchorElement) {
    const href = link.getAttribute('href') ?? '';
    if (!href.startsWith('note:')) {
      shown = { link, note: null, opening: '' };
      return;
    }
    const note = await call<Note>('note.get', { id: href.slice(5) }).catch(() => null);
    if (note && link.isConnected) shown = { link, note, opening: note.meta.synopsis || opening(note.content) };
  }

  function over(event: PointerEvent) {
    const link = (event.target as HTMLElement).closest('a');
    clearTimeout(timer);
    if (link === shown?.link) return;
    timer = setTimeout(() => (link ? void show(link) : (shown = null)), link ? 420 : 160);
  }

  $effect(() => {
    // The prop may have changed by the time this is taken down.
    const element = root;
    if (!element) return;
    const hide = () => {
      clearTimeout(timer);
      shown = null;
    };
    const leave = () => {
      clearTimeout(timer);
      timer = setTimeout(hide, 160);
    };
    element.addEventListener('pointerover', over);
    element.addEventListener('pointerleave', leave);
    element.addEventListener('keydown', hide);
    return () => {
      hide();
      element.removeEventListener('pointerover', over);
      element.removeEventListener('pointerleave', leave);
      element.removeEventListener('keydown', hide);
    };
  });
</script>

{#if shown}
  {const { link, note } = $derived(shown)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class={['peek', { address: !note }]}
    onpointerenter={() => clearTimeout(timer)}
    onpointerleave={() => (shown = null)}
    {@attach floatBy(() => link.getBoundingClientRect(), 'below')}
  >
    {#if note}
      <button type="button" onclick={(e) => onfollow(link.getAttribute('href')!, e.shiftKey || e.ctrlKey || e.metaKey)}>
        {#if note.meta.cover}<img src={mediaUrl(note.meta.cover, 160)} alt="" />{/if}
        <span class="text">
          <strong>{note.locked ? 'Protected note' : note.title || 'Untitled'}</strong>
          {#if shown.opening}<span>{shown.opening}</span>{/if}
        </span>
      </button>
    {:else}
      <button type="button" class="open" onclick={() => onfollow(link.href, false)}>
        <Icon name="arrow-square-out" size={15} />
        <span>{link.getAttribute('href')}</span>
        <kbd>{keys('Mod')}+click</kbd>
      </button>
    {/if}
  </div>
{/if}

<style>
  .peek {
    position: fixed;
    z-index: 38;
    width: 340px;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    box-shadow: var(--shadow);
    overflow: hidden;
  }
  .address {
    width: auto;
    max-width: 460px;
  }
  button {
    display: flex;
    gap: 12px;
    width: 100%;
    padding: 12px 14px;
    text-align: left;
  }
  button:hover {
    background: var(--panel);
  }
  .open {
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
  }
  .open span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  kbd {
    flex: none;
    font: inherit;
    font-size: var(--t-1);
    color: var(--ink-3);
  }
  img {
    width: 62px;
    height: 78px;
    flex: none;
    object-fit: cover;
    border-radius: var(--r-1);
  }
  .text {
    display: grid;
    align-content: start;
    gap: 3px;
    min-width: 0;
  }
  .text span {
    display: -webkit-box;
    overflow: hidden;
    font-size: var(--t-2);
    line-height: 1.5;
    color: var(--ink-2);
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 4;
    line-clamp: 4;
  }
</style>
