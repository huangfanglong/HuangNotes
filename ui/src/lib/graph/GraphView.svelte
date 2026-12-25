<script lang="ts" module>
  /** Stays while the app is open, so the next note is shown the same way. */
  const choice = $state({ steps: 2, tree: false });
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { call, reason } from '../api';
  import { library } from '../state/library.svelte';
  import { workspace } from '../state/workspace.svelte';
  import type { Changes, Graph } from '../types';
  import Button from '../ui/Button.svelte';
  import { openMenu } from '../ui/menu.svelte';
  import { plural } from '../words';
  import { drag } from './board/drag';
  import { inFrame, motionless, tween } from './board/motion';
  import { KINDS, nameOf } from './board/names';
  import { fonts } from './board/type.svelte';
  import { around } from './board/view';
  import { Viewport } from './board/viewport.svelte';
  import { WAYS } from './board/ways';
  import ZoomBar from './board/ZoomBar.svelte';
  import { connections, sentence, type Connection } from './connections';
  import { spread, type Dot, type Field } from './force';
  import GraphBar from './GraphBar.svelte';
  import GraphLegend from './GraphLegend.svelte';
  import { dotAt, towards } from './hit';
  import { dotScale, letter, type Fit, type Lettering } from './lettering';
  import NotePanel from './NotePanel.svelte';
  import { fitter, paint } from './paint';
  import { readPalette, watchPalette, type Palette } from './palette';

  let { id }: { id: string } = $props();

  const LIMIT = 400;

  let graph = $state.raw<Graph | null>(null);
  let failure = $state('');
  let selected = $state<string | null>(null);
  let over = $state<string | null>(null);
  let focused = $state(false);
  let host = $state.raw<HTMLElement>();
  let canvas = $state.raw<HTMLCanvasElement>();

  const known = $derived<ReadonlyMap<string, Connection[]>>(graph ? connections(graph) : new Map());
  const picked = $derived(graph?.nodes.find((node) => node.id === selected));
  const alone = $derived(graph !== null && graph.nodes.length < 2);

  // What changes with every frame is drawn, not bound.
  let field: Field | null = null;
  let palette: Palette | null = null;
  let fit: Fit | null = null;
  /** Lines and names as they were placed last. They stay right while the view only moves. */
  let placed: { key: string; lettering: Lettering } | null = null;
  let stopGlide = () => {};
  let stopDim = () => {};
  /** The note under the pointer with its neighbours. Stays set while the others come back. */
  let lit: { id: string; near: Set<string> } | null = null;
  let dim = 0;

  const viewport = new Viewport(
    // Names are wider than the dots they belong to.
    () => around((field?.dots ?? []).map(({ x, y, radius }) => ({ x: x - radius - 40, y: y - radius, width: 2 * radius + 80, height: 2 * radius + 20 }))),
    () => ({ x: 0, y: 0 }),
    0.45,
  );

  const draw = () => inFrame(render);
  /** Draws dots that have moved. */
  const redraw = () => {
    placed = null;
    draw();
  };
  /** The theme, the accent or the type has changed. */
  const restyle = () => {
    palette = fit = null;
    redraw();
  };

  function render() {
    const { size, view } = viewport;
    const pen = canvas?.getContext('2d');
    // It may have been closed since.
    if (!canvas || !pen || !host || !field || !size.width) return;
    const ratio = devicePixelRatio || 1;
    const [width, height] = [Math.round(size.width * ratio), Math.round(size.height * ratio)];
    if (canvas.width !== width || canvas.height !== height) [canvas.width, canvas.height] = [width, height];
    pen.setTransform(ratio, 0, 0, ratio, 0, 0);
    palette ??= readPalette(host);
    fit ??= fitter(pen, palette);
    const [over, near] = [lit?.id ?? null, lit?.near ?? new Set<string>()];
    const { dots, lines } = field;
    const key = [view.k, over, selected].join(' ');
    if (placed?.key !== key) {
      placed = { key, lettering: letter({ dots, lines, k: view.k, over, near, selected, fit, text: palette.text, small: palette.small }) };
    }
    paint(pen, { dots, lettering: placed.lettering, view, size, palette, over, near, dim, selected, active: focused });
  }

  const light = (note: string) => (lit = { id: note, near: new Set([note, ...(known.get(note) ?? []).map((one) => one.other.id)]) });

  /** Shows a graph. Notes that are here already move to their new places. */
  function take(next: Graph, keep: boolean) {
    if (keep && JSON.stringify(graph) === JSON.stringify(next)) return;
    stopGlide();
    field?.simulation.stop();
    const first = !field;
    const now = (field = spread(next, field?.dots ?? [], keep));
    now.simulation.on('tick', redraw);
    graph = next;
    if (!next.nodes.some((node) => node.id === selected)) selected = null;
    if (!next.nodes.some((node) => node.id === over)) over = null;
    else light(over!);
    if (first) {
      viewport.open();
      return redraw();
    }
    // The surface was shifted to put another note into the middle, so shift the view back.
    viewport.shift({ x: -now.shift.x, y: -now.shift.y });
    if (now.shift.x || now.shift.y) viewport.centre({ x: 0, y: 0 });
    const goal = now.dots.map(({ x, y }) => ({ x, y }));
    stopGlide = tween((t) => {
      for (const [i, dot] of now.dots.entries()) {
        const [from, to] = [now.start.get(dot.id)!, goal[i]!];
        dot.x = from.x + (to.x - from.x) * t;
        dot.y = from.y + (to.y - from.y) * t;
      }
      redraw();
    });
  }

  let asked = 0;
  async function load(keep: boolean) {
    const turn = ++asked;
    try {
      const next = await call<Graph>('graph.around', { id, depth: choice.steps, limit: LIMIT, tree: choice.tree });
      if (turn !== asked) return;
      failure = '';
      take(next, keep);
    } catch (e) {
      if (turn === asked) failure = reason(e);
    }
  }

  $effect(() => {
    void [id, choice.steps, choice.tree];
    untrack(() => void load(false));
  });
  $effect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    // Any note may have got a link to one of these, so every change of a note counts.
    const matters = ({ everything, notes, parents, content }: Changes) => everything || notes.length + parents.length + Object.keys(content).length > 0;
    const stop = library.onChange((changes) => {
      if (!matters(changes)) return;
      clearTimeout(timer);
      timer = setTimeout(() => void load(true), 400);
    });
    return () => {
      clearTimeout(timer);
      stop();
    };
  });

  $effect(() => {
    void [viewport.view, viewport.size, selected, focused];
    draw();
  });
  $effect(() => {
    void fonts.loaded;
    restyle();
  });
  $effect(() => watchPalette(restyle));
  $effect(() => {
    const now = over;
    untrack(() => {
      if (!now && !lit) return;
      stopDim();
      if (now) light(now);
      const from = dim;
      stopDim = tween((t) => {
        dim = from + ((now ? 1 : 0) - from) * t;
        if (t === 1 && !now) lit = null;
        draw();
      });
    });
  });
  onDestroy(() => {
    asked++;
    stopGlide();
    stopDim();
    field?.simulation.stop();
  });

  function under(event: MouseEvent): Dot | null {
    const { k } = viewport.view;
    return field && dotAt(field.dots, viewport.under(event), 5 / k, dotScale(k) / k);
  }

  const open = (note: string, beside = false) => workspace.open(note, { where: beside ? 'beside' : 'here' });
  const centre = (note: string) => workspace.show({ name: 'graph', id: note });

  function onpointerdown(event: PointerEvent) {
    if (event.button > 1) return;
    const dot = event.button ? null : under(event);
    // The one in the middle stays there, so it moves the view like the ground.
    if (!dot?.note.depth) return viewport.grab(event, () => (selected = dot?.id ?? null));
    const { simulation } = field!;
    drag(event, {
      start: () => {
        stopGlide();
        // The others only make room, so this comes to rest within a second.
        if (!motionless()) simulation.alphaDecay(0.09).alpha(0.15).alphaTarget(0.15).restart();
      },
      move: (now) => {
        const { x, y } = viewport.under(now);
        Object.assign(dot, { x, y, fx: x, fy: y });
        redraw();
      },
      // It stays where it was put, and the others come to rest around it.
      end: () => simulation.alphaTarget(0),
      click: () => (selected = dot.id),
    });
  }

  function oncontextmenu(event: MouseEvent) {
    // From the keyboard it is about the selected note.
    const note = under(event)?.id ?? (event.button === 2 ? null : selected);
    if (!note) return event.preventDefault();
    selected = note;
    openMenu(event, [
      { label: 'Open', icon: 'arrow-right', shortcut: 'Enter', run: () => open(note) },
      { label: 'Open beside', icon: 'square-split-horizontal', shortcut: 'Mod+Enter', run: () => open(note, true) },
      { label: 'Centre here', icon: 'target', disabled: note === id, run: () => centre(note) },
    ]);
  }

  function ondblclick(event: MouseEvent) {
    const dot = under(event);
    if (dot) open(dot.id);
  }

  function onkeydown(event: KeyboardEvent) {
    if (viewport.key(event)) return;
    const way = event.altKey ? undefined : WAYS[event.key];
    const now = field?.dots.find((dot) => dot.id === selected);
    if (way && field) {
      const next = now ? towards(field.dots, now, way) : field.dots[0];
      if (next) {
        selected = next.id;
        viewport.show({ x: next.x - 40, y: next.y - 40, width: 80, height: 80 });
      }
    } else if (event.key === 'Enter' && now) open(now.id, event.ctrlKey || event.metaKey);
    else if (event.key === 'Escape' && now) selected = null;
    else return;
    event.preventDefault();
  }

  const spoken = $derived.by(() => {
    if (!picked || !focused) return '';
    const count = known.get(picked.id)?.length ?? 0;
    return [nameOf(picked), KINDS[picked.kind], picked.words ? plural(picked.words, 'word') : '', plural(count, 'connection')].filter(Boolean).join(', ');
  });
</script>

<svelte:window onresize={draw} />

<div class="graph">
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    bind:this={host}
    class={['board', { panning: viewport.panning, over }]}
    role="application"
    tabindex="0"
    aria-label="Connections of {graph?.nodes[0] ? nameOf(graph.nodes[0]) : 'this note'}. Arrow keys go from note to note, Enter opens one."
    {@attach viewport.attach}
    {onpointerdown}
    {ondblclick}
    {oncontextmenu}
    {onkeydown}
    onpointermove={(e) => e.buttons || (over = under(e)?.id ?? null)}
    onpointerleave={() => (over = null)}
    onfocus={() => (focused = true)}
    onblur={() => (focused = false)}
  >
    <canvas bind:this={canvas} aria-hidden="true"></canvas>
  </div>

  {#if failure}
    <div class="message" role="alert">
      <p>{failure}</p>
      <Button onclick={() => load(true)}>Try again</Button>
    </div>
  {:else if alone}
    <div class="message">
      <h2>Nothing is connected to this note yet</h2>
      <p>Type @ in a text to link a note, or drag from one note to another on a map to relate them.</p>
      {#if !choice.tree}<Button onclick={() => (choice.tree = true)}>Show its place in the tree</Button>{/if}
    </div>
  {/if}

  <div class="top">
    <GraphBar bind:steps={choice.steps} bind:tree={choice.tree} />
    {#if picked}
      <div class="panel">
        <NotePanel
          note={picked}
          connections={known.get(picked.id) ?? []}
          outermost={picked.depth > 0 && picked.depth === choice.steps}
          onpick={(note) => (selected = note)}
          onopen={(beside) => open(picked.id, beside)}
          oncentre={() => centre(picked.id)}
          onclose={() => (selected = null)}
        />
      </div>
    {/if}
  </div>
  <div class="bottom">
    <GraphLegend tree={choice.tree} note={graph?.more ? `Not all notes are shown, only the nearest ${LIMIT}.` : ''} />
    <ZoomBar {viewport} />
  </div>

  <ul class="hidden-label" aria-label="Notes and their connections">
    {#each graph?.nodes ?? [] as node (node.id)}
      <li>{[nameOf(node), (known.get(node.id) ?? []).map(sentence).join(', ')].filter(Boolean).join(': ')}</li>
    {/each}
  </ul>
  <p class="hidden-label" aria-live="polite">{spoken}</p>
</div>

<style>
  .graph {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    border-top: 1px solid var(--line);
    container-type: inline-size;
  }
  .board {
    position: absolute;
    inset: 0;
    touch-action: none;
    user-select: none;
  }
  .board:focus-visible {
    outline-offset: -2px;
  }
  .over {
    cursor: pointer;
  }
  .panning {
    cursor: grabbing;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
  }

  /* Below the note itself, which is in the middle. */
  .message {
    position: absolute;
    top: calc(50% + 56px);
    left: 50%;
    display: grid;
    justify-items: center;
    gap: 10px;
    width: min(380px, calc(100% - 48px));
    translate: -50% 0;
    text-align: center;
  }
  .message h2 {
    font-size: var(--t-4);
  }
  .message p {
    color: var(--ink-2);
    text-wrap: pretty;
  }

  .top,
  .bottom {
    position: absolute;
    right: 12px;
    left: 12px;
    display: flex;
    justify-content: space-between;
    gap: 12px;
    pointer-events: none;
  }
  .top {
    top: 12px;
    align-items: flex-start;
    height: calc(100% - 76px);
  }
  .bottom {
    bottom: 12px;
    align-items: flex-end;
  }
  .top > :global(*),
  .bottom > :global(:last-child) {
    pointer-events: auto;
  }
  .panel {
    display: flex;
    flex-direction: column;
    width: 296px;
    max-height: 100%;
  }

  @container (max-width: 560px) {
    .top {
      flex-direction: column;
    }
    .panel {
      width: 100%;
      max-height: 46%;
    }
    .bottom > :global(ul) {
      flex-direction: column;
    }
  }
  @media print {
    .top,
    .bottom {
      display: none;
    }
  }
</style>
