<script lang="ts" module>
  import type { Revision } from '../lib/types';

  const REASONS: Record<Revision['reason'], string> = {
    auto: 'Kept while writing',
    saved: 'Kept by you',
    cut: 'Before a large cut',
    restore: 'Before an older version came back',
    replace: 'Before a replacement in the book',
    conflict: 'From another device',
  };

  export function versionReason(version: Revision): string {
    return version.label || REASONS[version.reason];
  }
</script>

<script lang="ts">
  import { call } from '../lib/api';
  import NotePicture from '../lib/editor/NotePicture.svelte';
  import StaticDoc from '../lib/editor/StaticDoc.svelte';
  import { lookStyle } from '../lib/look';
  import type { NoteSession } from '../lib/state/session.svelte';
  import { attempt, toasts } from '../lib/state/toasts.svelte';
  import { dateTime } from '../lib/time';
  import type { DiffBlock, DocNode } from '../lib/types';
  import Button from '../lib/ui/Button.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';

  let { version, session, onclose }: { version: Revision; session: NoteSession; onclose: () => void } = $props();

  let show = $state<'changes' | 'text'>('changes');
  let blocks = $state.raw<DiffBlock[] | null>(null);
  let doc = $state.raw<DocNode | null>(null);
  const kind = $derived(session.note!.kind);
  const prose = $derived(kind === 'text');

  $effect(() => {
    const { id } = version;
    void attempt(async () => {
      await session.flush();
      [blocks, doc] = await Promise.all([
        prose ? call<DiffBlock[]>('history.compare', { id }) : Promise.resolve([]),
        call<DocNode>('history.get', { id }),
      ]);
    });
  });

  const same = $derived(blocks?.every((b) => b.change === 'same') ?? false);

  /** Long unchanged stretches shrink to their first and last paragraph. */
  const pieces = $derived.by(() => {
    const out: (DiffBlock | { change: 'skipped'; count: number })[] = [];
    let run: DiffBlock[] = [];
    const flush = (last: boolean) => {
      const head = out.length ? 1 : 0;
      const tail = last ? 0 : 1;
      if (run.length > head + tail + 2) {
        out.push(...run.slice(0, head), { change: 'skipped', count: run.length - head - tail }, ...run.slice(run.length - tail));
      } else {
        out.push(...run);
      }
      run = [];
    };
    for (const block of blocks ?? []) {
      if (block.change === 'same') run.push(block);
      else {
        flush(false);
        out.push(block);
      }
    }
    flush(true);
    return out;
  });

  async function restore() {
    await attempt(async () => {
      await session.flush();
      await call('history.restore', { id: version.id });
      toasts.show('The older version is back. The one you had is in the history.');
      onclose();
    });
  }
</script>

<div class="bar">
  <div class="what">
    <strong>{versionReason(version)}</strong>
    <span class="quiet">{dateTime(version.at)}</span>
  </div>
  {#if prose}
    <div class="switch" role="group" aria-label="Show">
      <button type="button" aria-pressed={show === 'changes'} onclick={() => (show = 'changes')}>Changes since then</button>
      <button type="button" aria-pressed={show === 'text'} onclick={() => (show = 'text')}>Text as it was</button>
    </div>
  {/if}
  <Button kind="solid" icon="clock-counter-clockwise" onclick={restore}>Bring this back</Button>
  <IconButton icon="x" label="Back to the note" onclick={onclose} />
</div>

<div class="page" data-scroller>
  <div class="manuscript" style={lookStyle(session.look)} data-paragraphs={session.look.paragraphs} data-divider={session.chapter ? 'scene' : 'line'}>
    {#if show === 'text' || !prose}
      {#if doc && prose}<StaticDoc node={doc} />
      {:else if doc && kind !== 'map'}<NotePicture {kind} content={doc} title={session.title} rows={60} />
      {:else if doc}<p class="quiet">A relation map can be brought back, but not shown here.</p>{/if}
    {:else if same}
      <p class="quiet">Nothing has changed since this version.</p>
    {:else}
      {#each pieces as piece, i (i)}
        {#if piece.change === 'skipped'}
          <p class="skipped">{piece.count} unchanged paragraphs</p>
        {:else if piece.change === 'edited'}
          <p class="edited">{#each piece.spans as span, j (j)}{#if span.op === 'add'}<ins>{span.text}</ins>{:else if span.op === 'del'}<del>{span.text}</del>{:else}{span.text}{/if}{/each}</p>
        {:else}
          <div class={piece.change}><StaticDoc node={piece.block} /></div>
        {/if}
      {/each}
    {/if}
  </div>
</div>

<style>
  .bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 8px 16px;
    border-block: 1px solid var(--line);
    background: var(--panel);
  }
  .what {
    display: grid;
    flex: 1;
    min-width: 180px;
    font-size: var(--t-2);
  }
  .switch {
    display: flex;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-2);
    background: var(--page);
    overflow: hidden;
  }
  .switch button {
    height: 32px;
    padding: 0 12px;
    font-size: var(--t-2);
  }
  .switch button[aria-pressed='true'] {
    background: var(--tint);
    font-weight: 600;
  }
  .page {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    container-type: inline-size;
  }
  .manuscript {
    padding: 40px var(--gutter) 30vh;
  }
  .manuscript > :global(*) {
    text-indent: 0 !important;
    margin-bottom: 0.7em;
  }
  .same {
    color: var(--ink-3);
  }
  .added,
  ins {
    background: var(--good-tint);
    text-decoration: underline;
    text-decoration-color: var(--good);
    text-decoration-thickness: 1.5px;
    text-underline-offset: 0.2em;
  }
  .removed,
  del {
    background: var(--bad-tint);
    text-decoration: line-through;
    text-decoration-color: var(--bad);
  }
  .skipped {
    padding: 0.4em 0;
    font: var(--t-2) var(--sans);
    text-align: center;
    color: var(--ink-3);
  }
</style>
