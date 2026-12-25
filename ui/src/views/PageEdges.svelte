<script lang="ts">
  import type { Attachment } from 'svelte/attachments';
  import { on } from 'svelte/events';
  import { measureFor, RANGES, readLook, textWidth, widest, type Look } from '../lib/look';
  import { library } from '../lib/state/library.svelte';
  import type { NoteSession } from '../lib/state/session.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { attempt, toasts } from '../lib/state/toasts.svelte';
  import { hideTip, tipAt } from '../lib/ui/tip.svelte';

  let { session }: { session: NoteSession } = $props();

  type Side = 'left' | 'right';

  let page = $state.raw({ width: 1000, height: 600 });
  let dragging = $state(false);
  /** The edge that the pointer is near. Its line shows, and can be dragged. */
  let near = $state<Side | null>(null);
  /** On a small page the text takes all there is, and there is nothing to choose. */
  const wide = $derived(widest(page.width, session.look) > RANGES.measure[0]);

  /**
   * Nobody finds a line that shows only once the pointer is right on it. So it
   * shows from a little inside the text to well outside of it, for everyone who
   * doesn't just hurry past, and stays for a moment. Distances are in pixels,
   * times in milliseconds; `rest` is for a pointer that somebody left there.
   */
  const ZONE = { inside: 6, outside: 56, show: 50, hide: 300, rest: 2500 };

  const follow: Attachment<HTMLElement> = (element) => {
    const scroller = element.parentElement!;
    const watch = new ResizeObserver(() => (page = { width: scroller.offsetWidth, height: scroller.clientHeight }));
    watch.observe(scroller);

    let timer: ReturnType<typeof setTimeout> | undefined;
    let resting: ReturnType<typeof setTimeout> | undefined;
    let next: Side | null = null;
    const turn = (to: Side | null, after: number) => {
      clearTimeout(resting);
      if (to === next) return;
      next = to;
      clearTimeout(timer);
      timer = setTimeout(() => (near = to), after);
    };
    /** How far outside the text the pointer is. What can be pressed begins 6 pixels beside it, see below. */
    const beside = (side: Side, x: number) => {
      const line = element.querySelector(`.${side}`)?.getBoundingClientRect();
      if (!line) return NaN;
      return side === 'left' ? line.right + 6 - x : x - line.left + 6;
    };
    const listeners = [
      on(scroller, 'pointermove', (event) => {
        // A finger scrolls, a pressed button selects text, and under a page that
        // scrolls the pointer doesn't move at all.
        if (event.pointerType === 'touch' || event.buttons || !(event.movementX || event.movementY)) return;
        const side = (['left', 'right'] as const).find((side) => {
          const distance = beside(side, event.clientX);
          return distance >= -ZONE.inside && distance <= ZONE.outside;
        });
        element.style.setProperty('--y', `${event.clientY - scroller.getBoundingClientRect().top}px`);
        turn(side ?? null, side ? ZONE.show : ZONE.hide);
        if (side && !element.contains(event.target as Node)) resting = setTimeout(() => turn(null, 0), ZONE.rest);
      }),
      on(scroller, 'pointerdown', (event) => element.contains(event.target as Node) || turn(null, 0)),
      on(scroller, 'pointerleave', () => turn(null, ZONE.hide)),
      // Whoever writes looks at the words.
      on(scroller, 'keydown', () => turn(null, 0)),
    ];
    return () => {
      clearTimeout(timer);
      clearTimeout(resting);
      watch.disconnect();
      for (const off of listeners) off();
    };
  };

  const say = (event: PointerEvent, text: string) => tipAt(text, event.clientX, event.clientY + 14);

  /** One edge of the text; `out` is the direction in which it makes the text wider. */
  const edge = (out: -1 | 1): Attachment<HTMLElement> => (line) => {
    let hint: ReturnType<typeof setTimeout> | undefined;
    const quiet = () => {
      clearTimeout(hint);
      hideTip();
    };

    function drag(event: PointerEvent) {
      if (event.button !== 0) return;
      quiet();
      const { look } = session;
      const { width } = page;
      const [from, before] = [event.clientX, textWidth(width, look)];
      let measure: Look['measure'] | null = null;
      line.setPointerCapture(event.pointerId);
      dragging = true;
      const finish = () => {
        for (const off of listeners) off();
        dragging = false;
        hideTip();
        if (measure !== null) keep(measure === 'full' ? measure : Math.round(measure));
        session.trying = null;
      };
      const listeners = [
        on(line, 'pointermove', (e) => {
          const moved = (e.clientX - from) * out;
          // A click, or the first of two, is no change.
          if (measure === null && Math.abs(moved) < 3) return;
          // The text stays in the middle, so its other edge moves as well.
          measure = measureFor(before + 2 * moved, width, look);
          session.trying = { measure };
          line.parentElement!.style.setProperty('--y', `${e.clientY - line.getBoundingClientRect().top}px`);
          say(e, measure === 'full' ? 'Full width' : `${Math.round(measure)} characters`);
        }),
        on(line, 'lostpointercapture', finish),
        on(
          window,
          'keydown',
          (e) => {
            if (e.key !== 'Escape') return;
            e.preventDefault();
            e.stopPropagation();
            measure = null;
            finish();
            line.releasePointerCapture(event.pointerId);
          },
          { capture: true },
        ),
      ];
    }

    const listeners = [
      on(line, 'pointerdown', drag),
      // The caret stays in the text and nothing gets selected.
      on(line, 'mousedown', (event) => event.preventDefault()),
      on(line, 'dblclick', () => void session.setLook({ measure: undefined })),
      on(line, 'pointerenter', (event) => {
        if (dragging) return;
        const back = session.own.measure === undefined ? '' : '\nDouble-click: back to the default';
        hint = setTimeout(() => say(event, `Drag to change the page width${back}`), 700);
      }),
      on(line, 'pointerleave', () => dragging || quiet()),
    ];
    return () => {
      quiet();
      for (const off of listeners) off();
    };
  };

  /** The width is for this note, as under Aa. The first time it can go on to all others. */
  function keep(measure: Look['measure']) {
    const first = session.own.measure === undefined;
    void session.setLook({ measure });
    if (!first) return;
    const book = session.note?.places[0]?.find((c) => c.kind === 'book');
    toasts.show(`Only this ${session.note?.kind === 'book' ? 'book' : 'note'} has the new page width.`, {
      label: book ? 'Use it for the whole book' : 'Use it for all notes',
      run: () =>
        attempt(async () => {
          if (book) {
            await library.setMeta(book.id, { look: { ...readLook(book.look), measure } });
            await session.load();
          } else {
            settings.set('measure', measure);
          }
          await session.setLook({ measure: undefined });
        }),
    });
  }
</script>

<!-- Both edges of the text. Nothing shows until the pointer comes near one. For the keyboard there is the slider under Aa. -->
<div
  class={['edges', 'manuscript', { dragging }]}
  data-near={near}
  aria-hidden="true"
  style:--height="{page.height}px"
  {@attach follow}
>
  {#if wide}
    <span class="left" {@attach edge(-1)}></span>
    <span class="right" {@attach edge(1)}></span>
  {/if}
</div>

<style>
  /* Stays with what is on screen while the text scrolls under it. */
  .edges {
    position: sticky;
    top: 0;
    z-index: 1;
    flex: none;
    height: 0;
    pointer-events: none;
  }
  /* From 6 to 30 pixels beside the text. A selection may begin right before its first letter. */
  span {
    --tone: var(--line-strong);
    position: absolute;
    top: 0;
    width: 24px;
    height: var(--height);
    opacity: 0;
    transition: opacity 240ms;
    cursor: ew-resize;
    touch-action: none;
  }
  .left {
    left: calc(var(--gutter) - 30px);
  }
  .right {
    right: calc(var(--gutter) - 30px);
  }
  [data-near='left'] .left,
  [data-near='right'] .right,
  .dragging span {
    opacity: 1;
    pointer-events: auto;
    transition-duration: 90ms;
  }
  span:hover,
  .dragging span {
    --tone: var(--accent);
  }
  /* The line, and on it a grip beside the pointer. */
  span::before,
  span::after {
    content: '';
    position: absolute;
    left: 50%;
    translate: -50% 0;
    background: var(--tone);
    transition: background var(--quick);
  }
  span::before {
    inset-block: 8px;
    width: 2px;
    border-radius: 1px;
  }
  span::after {
    top: clamp(12px, calc(var(--y, 50%) - 26px), calc(100% - 64px));
    width: 6px;
    height: 52px;
    border-radius: 3px;
  }
  @media print {
    .edges {
      display: none;
    }
  }
</style>
