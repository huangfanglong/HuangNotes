<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { call } from '../api';
  import { ROWS } from '../editor/paste';
  import { noteIcon } from '../icons';
  import { attempt, toasts } from '../state/toasts.svelte';
  import { workspace } from '../state/workspace.svelte';
  import type { DocNode, GraphEdge } from '../types';
  import IconButton from '../ui/IconButton.svelte';
  import { openMenu, type MenuEntry } from '../ui/menu.svelte';
  import Bar from './board/Bar.svelte';
  import { findNotes, type Choice } from './board/choices';
  import { Glide } from './board/glide.svelte';
  import { nameOf } from './board/names';
  import Picker, { type Anchor } from './board/Picker.svelte';
  import { fonts } from './board/type.svelte';
  import { around, middle, toSurface, type Point } from './board/view';
  import { Viewport } from './board/viewport.svelte';
  import WordButton from './board/WordButton.svelte';
  import ZoomBar from './board/ZoomBar.svelte';
  import Card from './Card.svelte';
  import { typesetting } from './cards';
  import { connections, sentence } from './connections';
  import FreeText from './FreeText.svelte';
  import { Gestures, type Item } from './gestures.svelte';
  import { placeTags } from './labels';
  import MapLines, { between, tipOf } from './MapLines.svelte';
  import { cardMenu, groundMenu, relationMenu, textMenu } from './mapmenus';
  import RelationLabel from './RelationLabel.svelte';
  import { RelationMap } from './relationmap.svelte';
  import { fan, labelAt, pathOf } from './routes';
  import { tidy } from './tidy';

  interface Props {
    content: DocNode;
    version: number;
    readonly: boolean;
    /** Misspelled words are marked. */
    spelling: boolean;
    onedit: (read: () => DocNode) => void;
  }
  let { content, version, readonly, spelling, onedit }: Props = $props();

  /** Room between lines that connect the same two cards, enough for a label. */
  const SPACING = 28;

  const map = untrack(() => new RelationMap(content, () => onedit(() => map.content())));
  let host = $state.raw<HTMLElement>()!;
  let dropping = $state(false);
  // One of these is open at a time: notes to add, a card to relate, words for a relation.
  let adding = $state.raw<{ at: Anchor; to: () => Point } | null>(null);
  let relating = $state.raw<{ at: Anchor; from: string } | null>(null);
  let asking = $state.raw<{ at: Anchor; ends: Pick<GraphEdge, 'from' | 'to'>; edge?: GraphEdge } | null>(null);

  const ids = $derived(map.plan.places.map((place) => place.note).join(' '));
  $effect(() => map.known.follow(ids ? ids.split(' ') : []));

  const type = $derived((void fonts.loaded, typesetting()));
  const related = $derived(connections({ nodes: [...map.known.notes.values()], edges: map.relations }));
  const cards = $derived(
    map.plan.places.map(({ note: id, x, y }) => {
      const note = map.known.notes.get(id);
      const gone = map.known.ready && !note;
      const name = note ? nameOf(note) : gone ? 'Deleted note' : '';
      const icon = note ? (note.locked ? 'lock-simple' : noteIcon(note)) : null;
      const cover = note?.cover ?? null;
      const set = type.card(name, icon !== null, cover !== null);
      const label = [name, ...(related.get(id) ?? []).map(sentence)].join('. ');
      return { id, note, gone, name, icon, cover, set, label, x: x - set.width / 2, y: y - set.height / 2, width: set.width, height: set.height };
    }),
  );
  const texts = $derived.by(() => {
    const { writing } = map;
    const all = map.plan.texts.map((text) => (text.id === writing?.id ? writing : text));
    if (writing && !all.includes(writing)) all.push(writing);
    return all.map((text) => {
      const set = type.text(text.text);
      return { ...text, text, set, width: set.width, height: set.height };
    });
  });
  const items = $derived<Item[]>([...cards, ...texts]);
  const cardOf = (id: string | undefined | null) => cards.find((card) => card.id === id);
  const nameFor = (id: string) => cardOf(id)?.name ?? '';

  const viewport = new Viewport(
    () => around(items),
    () => middle(around(items)!),
  );
  const { x, y, k } = $derived(viewport.view);

  // Another device changed the map. What was in view stays in view.
  let seen = untrack(() => version);
  $effect.pre(() => {
    if (version === seen) return;
    seen = version;
    untrack(() => {
      const empty = !items.length;
      map.read(content);
      if (empty) viewport.open();
    });
  });
  onDestroy(() => map.finishText());

  const glide = new Glide();
  $effect.pre(() => {
    const goal = new Map<string, Point>(items.map((one) => [one.id, { x: one.x, y: one.y }]));
    untrack(() => glide.to(goal, map.writing !== null));
  });

  const gestures = new Gestures({
    map,
    viewport,
    glide,
    items: () => items,
    cards: () => cards.filter((card) => card.note),
    // A list that opened before the press is over would take it for a click elsewhere and close.
    ondraw: (from, to) => setTimeout(() => ask({ from, to })),
  });

  /** Where something is drawn now, on its way or under the pointer. */
  const now = (one: Item): Item => {
    const { x, y } = glide.at.get(one.id) ?? one;
    const by = (map.picked.has(one.id) && gestures.lift) || { x: 0, y: 0 };
    return { id: one.id, x: x + by.x, y: y + by.y, width: one.width, height: one.height };
  };
  const lines = $derived.by(() => {
    const boxes = new Map(cards.map((card) => [card.id, now(card)]));
    const edges = map.relations.filter((edge) => boxes.has(edge.from) && boxes.has(edge.to));
    const steps = fan(edges);
    const drawn = edges.flatMap((edge, i) => {
      const route = between(boxes.get(edge.from)!, boxes.get(edge.to)!, steps[i]! * SPACING);
      return route ? { id: edge.id!, edge, route, t: labelAt(route, steps[i]!, SPACING, 24), ...type.label(edge.label) } : [];
    });
    const labels = placeTags(drawn, [...boxes.values()]);
    return drawn.map((line, i) => ({ ...line, label: labels[i]! }));
  });
  const drawing = $derived.by(() => {
    const from = cardOf(gestures.reach?.from);
    return from ? between(from, cardOf(gestures.reach!.over) ?? gestures.reach!.to) : null;
  });

  const open = (id: string, beside = true) => map.known.notes.has(id) && workspace.open(id, { where: beside ? 'beside' : 'here' });
  const inView = () => toSurface(viewport.view, { x: viewport.size.width / 2, y: viewport.size.height / 2 });

  function show(ids: ReadonlySet<string>) {
    const box = around(items.filter((one) => ids.has(one.id)));
    if (box) viewport.show(box);
  }

  function addNotes(notes: string[], at: Point) {
    map.add(notes, at, items);
    show(map.picked);
  }

  async function notesToAdd(text: string): Promise<Choice[]> {
    return (await findNotes(text)).map((note) => ({ ...note, taken: map.has(note.id) }));
  }

  async function cardsToRelate(text: string): Promise<Choice[]> {
    return cards
      .filter((card) => card.note && card.id !== relating?.from && card.name.toLowerCase().includes(text.toLowerCase()))
      .map((card) => ({ id: card.id, title: card.name, icon: card.icon }));
  }

  /** Asks for the words of a new relation, or of one that is there. */
  function ask(ends: Pick<GraphEdge, 'from' | 'to'>, edge?: GraphEdge) {
    const box = around([cardOf(ends.from), cardOf(ends.to)].filter((card) => card !== undefined));
    const at = lines.find((line) => line.id === edge?.id)?.label ?? (box ? middle(box) : inView());
    const { x, y } = viewport.outside(at);
    asking = { at: { x: x - 165, y: y + 14, above: y - 14 }, ends, edge };
  }

  /** What was typed comes first, then the words used before. */
  async function words(text: string): Promise<Choice[]> {
    const used = await call<string[]>('relation.labels').catch(() => []);
    const fits = used.filter((label) => label !== text && label.toLowerCase().includes(text.toLowerCase()));
    return [text, ...fits].map((label) => ({ id: `=${label}`, title: label || 'No words', icon: label === text ? 'pencil-simple' : 'tag' }));
  }

  function relate(label: string) {
    const { ends, edge } = asking!;
    void attempt(() => (edge ? map.rename(edge, label) : map.relate({ from: ends.from, to: ends.to, label })));
  }

  function remove() {
    const edge = map.relations.find((one) => one.id === map.relation);
    if (edge) {
      void attempt(async () => {
        await map.unrelate(edge);
        toasts.show('The relation is gone from both notes.');
      });
    } else {
      const count = map.remove();
      if (count) toasts.show(count === 1 ? 'Taken off the map. The note itself stays.' : `${count} notes were taken off the map. The notes themselves stay.`);
    }
    // What had the focus is gone.
    host.focus({ preventScroll: true });
  }

  function tidyUp() {
    map.arrange(tidy(cards, map.relations, texts));
    viewport.fit();
  }

  /** What an event is about. */
  function about(event: Event) {
    const target = event.target as Element;
    const read = (name: 'item' | 'relation') => target.closest<HTMLElement | SVGElement>(`[data-${name}]`)?.dataset[name];
    const relation = read('relation');
    return { target, item: read('item'), relation: map.relations.find((edge) => edge.id === relation) };
  }

  function onpointerdown(event: PointerEvent) {
    const { target, item, relation } = about(event);
    if (event.button > 1 || target.closest('textarea')) return;
    if (event.button === 1) viewport.grab(event);
    else if (item && target.closest('.handle')) gestures.draw(event, item);
    else if (item) gestures.carry(event, item, readonly);
    else if (relation) map.pickRelation(relation.id);
    else if (gestures.framing || event.shiftKey) gestures.select(event);
    else viewport.grab(event, () => map.pick([]));
  }

  function ondblclick(event: MouseEvent) {
    const { target, item, relation } = about(event);
    if (target.closest('textarea, .handle')) return;
    if (item && map.has(item)) open(item);
    else if (readonly) return;
    else if (item) map.editText(item);
    else if (relation) ask(relation, relation);
    else map.addText(viewport.under(event));
  }

  function oncontextmenu(event: MouseEvent) {
    const { target, item, relation } = about(event);
    if (target.closest('textarea')) return;
    if (relation) map.pickRelation(relation.id);
    else if (item && !map.picked.has(item)) map.pick([item]);
    const [at, to] = [{ x: event.clientX, y: event.clientY }, viewport.under(event)];
    let entries: MenuEntry[];
    if (relation) {
      entries = relationMenu({ edit: () => ask(relation, relation), turn: () => attempt(() => map.turn(relation)), remove }, readonly);
    } else if (item && map.has(item)) {
      const is = { there: map.known.notes.has(item), alone: cards.length < 2, selected: map.picked.size, readonly };
      entries = cardMenu({ open: (beside) => open(item, beside), relate: () => (relating = { at, from: item }), remove }, is);
    } else if (item) {
      entries = textMenu({ edit: () => map.editText(item), remove }, readonly);
    } else {
      entries = groundMenu({ notes: () => (adding = { at, to: () => to }), text: () => map.addText(to), fit: () => viewport.fit() }, readonly);
    }
    if (entries.length) openMenu(event, entries);
    else event.preventDefault();
  }

  function ondragover(event: DragEvent) {
    if (readonly || !event.dataTransfer?.types.includes(ROWS)) return;
    event.preventDefault();
    // The note stays where it is in the tree.
    event.dataTransfer.dropEffect = 'link';
    dropping = true;
  }

  function ondrop(event: DragEvent) {
    dropping = false;
    const data = event.dataTransfer?.getData(ROWS);
    if (!data || readonly) return;
    event.preventDefault();
    addNotes((JSON.parse(data) as { id: string }[]).map((row) => row.id), viewport.under(event));
  }

  /** Whatever gets the focus from the keyboard is selected and in view. */
  function onfocusin(event: FocusEvent) {
    const { target, item, relation } = about(event);
    if (!target.matches(':focus-visible')) return;
    if (relation) map.pickRelation(relation.id);
    if (!item) return;
    if (!map.picked.has(item)) map.pick([item]);
    show(new Set([item]));
  }

  const STEPS: Record<string, Point> = { ArrowLeft: { x: -8, y: 0 }, ArrowRight: { x: 8, y: 0 }, ArrowUp: { x: 0, y: -8 }, ArrowDown: { x: 0, y: 8 } };

  function onkeydown(event: KeyboardEvent) {
    if (viewport.key(event)) return;
    const { item, relation } = about(event);
    const mod = event.ctrlKey || event.metaKey;
    const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
    const step = event.altKey || mod ? undefined : STEPS[key];
    const edits = key === 'Enter' || key === 'F2';
    if (key === 'Enter' && item && map.has(item)) open(item);
    else if (key === 'Escape' && (map.picked.size || map.relation)) map.pick([]);
    else if (mod && key === 'a') map.pick(items.map((one) => one.id));
    else if (readonly) return;
    else if (step && map.picked.size) {
      const far = event.shiftKey ? 5 : 1;
      map.nudge({ x: step.x * far, y: step.y * far });
      if (item) show(new Set([item]));
    } else if (edits && item && !map.has(item)) map.editText(item);
    else if (edits && relation) ask(relation, relation);
    else if ((key === 'Delete' || key === 'Backspace') && (map.picked.size || map.relation)) remove();
    else if (mod && key === 'z') void attempt(() => (event.shiftKey ? map.undo.redo() : map.undo.undo()));
    else if (mod && key === 'y') void attempt(() => map.undo.redo());
    else return;
    event.preventDefault();
  }
</script>

<div class="map">
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
  <div
    bind:this={host}
    class={['board', { grabbed: viewport.panning || gestures.lift, crossed: gestures.framing || gestures.frame || gestures.reach, dropping }]}
    role="application"
    aria-label="Relation map. Tab goes from card to card, arrow keys move them, Enter opens a note."
    tabindex="-1"
    {@attach viewport.attach}
    {onpointerdown}
    {ondblclick}
    {oncontextmenu}
    {onfocusin}
    {onkeydown}
    {ondragover}
    ondragleave={(e) => host.contains(e.relatedTarget as Node | null) || (dropping = false)}
    {ondrop}
  >
    <div class="surface" style:transform="translate({x}px, {y}px) scale({k})">
      <MapLines {lines} picked={map.relation} />
      {#each cards as card (card.id)}
        <Card
          {...card}
          at={now(card)}
          picked={map.picked.has(card.id)}
          lifted={gestures.lift !== null && map.picked.has(card.id)}
          target={gestures.reach?.over === card.id}
          {readonly}
        />
      {/each}
      {#each texts as one (one.id)}
        <FreeText {map} text={one.text} at={now(one)} set={one.set} picked={map.picked.has(one.id)} {spelling} />
      {/each}
      {#each lines as { id, edge, label } (id)}
        <RelationLabel {id} text={edge.label} sentence="{nameFor(edge.from)} {edge.label || 'related to'} {nameFor(edge.to)}" at={label} picked={id === map.relation} />
      {/each}
      <svg aria-hidden="true">
        {#each gestures.guides as { axis, at, from, to } (`${axis} ${at}`)}
          <path d={axis === 'x' ? `M${at} ${from}V${to}` : `M${from} ${at}H${to}`} />
        {/each}
        {#if gestures.frame}<rect {...gestures.frame} />{/if}
        {#if drawing}
          <path class="new" d={pathOf(drawing)} />
          <polygon points={tipOf(drawing)} />
        {/if}
      </svg>
    </div>
  </div>

  {#if !items.length}
    <div class="message">
      <h2>This map is empty</h2>
      <p>Add notes with the button below, or drag them here from the tree. To relate two of them, drag from the edge of one card to the other.</p>
    </div>
  {/if}

  <div class="bars">
    {#if !readonly}
      <Bar label="Map">
        <WordButton
          icon="plus"
          onclick={(e) => {
            const { left, top, bottom } = e.currentTarget.getBoundingClientRect();
            adding = { at: { x: left, y: bottom + 8, above: top - 8 }, to: inView };
          }}>Add notes</WordButton
        >
        <IconButton icon="text-aa" label="Add a text" onclick={() => map.addText(inView())} />
        <IconButton icon="selection-all" label="Select with a frame" shortcut="Shift" on={gestures.framing} onclick={() => (gestures.framing = !gestures.framing)} />
        <WordButton disabled={cards.length < 2} onclick={tidyUp}>Tidy up</WordButton>
        <hr />
        <IconButton icon="arrow-u-up-left" label="Undo" shortcut="Mod+Z" disabled={!map.undo.canUndo} onclick={() => attempt(() => map.undo.undo())} />
        <IconButton icon="arrow-u-up-right" label="Redo" shortcut="Mod+Y" disabled={!map.undo.canRedo} onclick={() => attempt(() => map.undo.redo())} />
      </Bar>
    {/if}
    <ZoomBar {viewport} />
  </div>
</div>

{#if adding}
  <Picker at={adding.at} label="Add notes to the map" empty="No note has that title." find={notesToAdd} stay onpick={(note) => addNotes([note.id], adding!.to())} onclose={() => (adding = null)} />
{/if}
{#if relating}
  <Picker
    at={relating.at}
    label="Relate it to"
    empty="No card has that title."
    find={cardsToRelate}
    onpick={(card) => ask({ from: relating!.from, to: card.id })}
    onclose={() => (relating = null)}
  />
{/if}
{#if asking}
  <Picker
    at={asking.at}
    heading="How is {nameFor(asking.ends.from)} related to {nameFor(asking.ends.to)}?"
    label="For example: sister of, in love with"
    value={asking.edge?.label}
    find={words}
    onpick={(choice) => relate(choice.id.slice(1))}
    onleave={(text) => text && relate(text)}
    onclose={() => (asking = null)}
  />
{/if}

<style>
  .map {
    position: relative;
    flex: 1;
    min-height: 0;
    background: var(--page);
  }
  .board {
    position: absolute;
    inset: 0;
    overflow: clip;
    touch-action: none;
    user-select: none;
  }
  .board:focus-visible {
    outline: none;
  }
  .grabbed {
    cursor: grabbing;
  }
  .crossed {
    cursor: crosshair;
  }
  .board.dropping {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .surface {
    position: absolute;
    top: 0;
    left: 0;
    transform-origin: 0 0;
  }
  svg {
    position: absolute;
    z-index: 3;
    width: 1px;
    height: 1px;
    overflow: visible;
    fill: none;
    stroke: var(--accent);
    pointer-events: none;
  }
  .new {
    stroke-width: 2;
  }
  polygon {
    fill: var(--accent);
    stroke: none;
  }
  rect {
    fill: color-mix(in oklch, var(--accent) 9%, transparent);
  }

  .message {
    position: absolute;
    top: 38%;
    left: 50%;
    display: grid;
    gap: 8px;
    width: min(400px, calc(100% - 48px));
    translate: -50% 0;
    text-align: center;
    pointer-events: none;
  }
  .message h2 {
    font-size: var(--t-4);
  }
  .message p {
    color: var(--ink-2);
    text-wrap: pretty;
  }

  .bars {
    position: absolute;
    right: 12px;
    bottom: 12px;
    left: 12px;
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 8px;
    pointer-events: none;
  }
  .bars > :global(*) {
    pointer-events: auto;
  }
  .bars > :global(:last-child) {
    margin-left: auto;
  }
  @media print {
    .bars {
      display: none;
    }
  }
</style>
