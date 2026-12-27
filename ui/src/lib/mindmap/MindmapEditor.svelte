<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import Bar from '../graph/board/Bar.svelte';
  import { findNotes } from '../graph/board/choices';
  import { drag } from '../graph/board/drag';
  import { Glide } from '../graph/board/glide.svelte';
  import { Known } from '../graph/board/known.svelte';
  import { nameOf } from '../graph/board/names';
  import Picker, { type Anchor } from '../graph/board/Picker.svelte';
  import { fonts } from '../graph/board/type.svelte';
  import { middle, toSurface, touches, type Point } from '../graph/board/view';
  import { Viewport } from '../graph/board/viewport.svelte';
  import { WAYS } from '../graph/board/ways';
  import ZoomBar from '../graph/board/ZoomBar.svelte';
  import { listIcon } from '../icons';
  import { workspace } from '../state/workspace.svelte';
  import type { DocNode } from '../types';
  import IconButton from '../ui/IconButton.svelte';
  import { openMenu } from '../ui/menu.svelte';
  import { keys } from '../ui/tip.svelte';
  import { plural } from '../words';
  import { clipboard } from './clipboard';
  import { arrange, branch, inner, outer } from './layout';
  import { typesetter } from './looks';
  import { coloursMenu, topicMenu, type Actions } from './menus';
  import { Mindmap } from './mindmap.svelte';
  import { notesIn, type Topic } from './model';
  import { dropAt, hintFor, neighbour, type Drop } from './moves';
  import TopicBox, { type Sign } from './TopicBox.svelte';
  import TopicField from './TopicField.svelte';

  interface Props {
    content: DocNode;
    version: number;
    readonly: boolean;
    /** Misspelled words are marked. */
    spelling: boolean;
    onedit: (read: () => DocNode) => void;
  }
  let { content, version, readonly, spelling, onedit }: Props = $props();

  const changed = () => {
    // Topics fold in a note that can't be edited too, but that isn't kept.
    if (!readonly) onedit(() => map.content());
  };
  const map: Mindmap = untrack(() => new Mindmap(content, changed));
  const help = $props.id();

  let field = $state.raw<TopicField>()!;
  let focused = $state(false);
  /** A finger selects without calling up the keyboard on screen. */
  let touched = $state(false);
  let tall = $state(0);
  let linking = $state.raw<Anchor | null>(null);
  let dragged = $state.raw<{ id: string; at: Point; drop: Drop | null } | null>(null);

  const writing = $derived(map.draft !== null);
  const setText = $derived((void fonts.loaded, typesetter()));
  const setting = (topic: Topic, depth: number) => {
    const open = topic.id === map.selected && map.draft !== null;
    const set = setText({ text: open ? map.draft! : topic.text, linked: !!topic.note, open }, depth);
    return open && tall > set.height ? { ...set, height: tall } : set;
  };
  const layout = $derived(
    arrange(map.root, (topic, depth) => {
      const { width, height } = setting(topic, depth);
      return { width, height };
    }),
  );
  const here = $derived(layout.byId.get(map.selected) ?? layout.topics[0]!);

  const viewport = new Viewport(
    () => layout.bounds,
    () => middle(layout.topics[0]!),
    0.6,
  );
  const { x, y, k } = $derived(viewport.view);

  // Another device changed the note. What was in view stays in view.
  let seen = untrack(() => version);
  $effect.pre(() => {
    if (version === seen) return;
    seen = version;
    untrack(() => {
      const bare = map.bare;
      map.read(content);
      if (bare) viewport.open();
    });
  });
  onDestroy(() => map.commit());

  const glide = new Glide();
  let shown = 0;
  $effect.pre(() => {
    const goal = new Map<string, Point>(layout.topics.map((one) => [one.id, { x: one.x, y: one.y }]));
    // While someone types, the rest makes room at once.
    const still = !shown || (writing && goal.size === shown);
    shown = goal.size;
    // A new topic comes out of the one it belongs to.
    untrack(() => glide.to(goal, still, (id) => glide.at.get(layout.byId.get(id)!.parent ?? '')));
  });

  const known = new Known();
  const notes = $derived(notesIn(map.root).join(' '));
  $effect(() => known.follow(notes ? notes.split(' ') : []));

  function signOf(note: string | undefined): Sign | undefined {
    if (!note) return undefined;
    const found = known.notes.get(note);
    if (found) return { icon: listIcon(found), text: `Open “${nameOf(found)}” beside` };
    return known.ready ? { icon: 'link-break', text: 'The linked note was deleted' } : { icon: 'link-simple', text: 'Open the note beside' };
  }

  /** The topics in the window. All of a large map would be slow to draw. */
  const visible = $derived.by(() => {
    if (layout.topics.length < 250) return layout.topics;
    const from = toSurface(viewport.view, { x: -300, y: -300 });
    const box = { ...from, width: (viewport.size.width + 600) / k, height: (viewport.size.height + 600) / k };
    return layout.topics.filter((one) => touches(one, box) || one.id === map.selected);
  });

  /** The dragged topic and everything inside it. */
  const moving = $derived.by(() => {
    const ids = new Set<string>();
    if (dragged) for (const one of layout.topics) if (one.id === dragged.id || ids.has(one.parent ?? '')) ids.add(one.id);
    return ids;
  });
  const drawn = (id: string) => ({ ...layout.byId.get(id)!, ...glide.at.get(id) });
  const branches = (faded: boolean) =>
    layout.topics
      .filter((one) => one.parent && moving.has(one.id) === faded)
      .map((one) => {
        const parent = drawn(one.parent!);
        return branch(outer(parent, one.side!), inner(drawn(one.id), one.side!), parent.depth);
      })
      .join('');
  const hint = $derived(dragged?.drop ? hintFor(layout, dragged.drop, dragged.id) : null);

  const spoken = $derived.by(() => {
    if (!focused || writing) return '';
    const { topic, depth, hidden } = here;
    const inside = hidden ? `${plural(hidden, 'topic')} folded away` : topic.children.length ? `${topic.children.length} inside` : '';
    return [topic.text || 'No text', `step ${depth + 1}`, inside].filter(Boolean).join(', ');
  });

  const actions: Actions = {
    edit: () => field.edit(),
    inside: () => add('inside'),
    after: () => add('after'),
    link: () => {
      const [top, bottom] = [viewport.outside(here), viewport.outside({ x: here.x, y: here.y + here.height })];
      linking = { x: top.x, y: bottom.y + 6, above: top.y - 6 };
    },
    follow,
    clipboard: (what) => field.clip(what),
    paste: () => map.paste(clipboard.topics),
  };

  function add(where: 'inside' | 'after') {
    map.add(where);
    void field.edit();
  }

  function follow() {
    const { note } = map.topic;
    if (note && (known.notes.has(note) || !known.ready)) workspace.open(note, { where: 'beside' });
  }

  function oncommand(event: KeyboardEvent): boolean {
    if (viewport.key(event)) return true;
    const mod = event.ctrlKey || event.metaKey;
    const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
    const way = WAYS[key];
    if (way && event.altKey) {
      if (!readonly) map.shift(way);
    } else if (way) map.select(neighbour(layout, map.selected, way) ?? map.selected);
    else if (key === 'Home') map.select(map.root.id);
    else if (key === ' ') map.fold();
    else if (key === 'Enter' && mod) follow();
    else if (readonly || event.altKey || (key === 'Tab' && event.shiftKey)) return false;
    else if (key === 'Enter' && event.shiftKey) void field.edit(`${map.topic.text}\n`);
    else if (key === 'Enter') add('after');
    else if (key === 'Tab') add('inside');
    else if (key === 'F2') void field.edit();
    else if (key === 'Delete' || key === 'Backspace') map.remove();
    else if (mod && key === 'z') void (event.shiftKey ? map.undo.redo() : map.undo.undo());
    else if (mod && key === 'y') void map.undo.redo();
    else return false;
    viewport.show(here);
    return true;
  }

  const topicAt = (event: Event) => (event.target as HTMLElement).closest<HTMLElement>('[data-topic]')?.dataset.topic;
  const inControl = (event: Event) => (event.target as HTMLElement).closest('button, textarea') !== null;

  function onpointerdown(event: PointerEvent) {
    if (inControl(event) || event.button > 1) return;
    touched = event.pointerType === 'touch';
    field.finish();
    if (!touched) field.focus();
    const id = event.button ? undefined : topicAt(event);
    if (id) map.select(id);
    if (!id || id === map.root.id || readonly) return viewport.grab(event);

    const box = drawn(id);
    const move = (now: PointerEvent) => {
      const p = viewport.under(now);
      // Below the pointer, so that it doesn't cover the place it would go to.
      const at = { x: p.x + 16 / viewport.view.k, y: p.y + 18 / viewport.view.k };
      dragged = { id, at, drop: dropAt(layout, p, id) };
      viewport.drift(now, () => move(now));
    };
    drag(event, {
      move,
      end: (kept) => {
        viewport.rest();
        if (kept && dragged?.drop) {
          glide.carry(moving, { x: dragged.at.x - box.x, y: dragged.at.y - box.y });
          map.move(id, dragged.drop.slot);
        }
        dragged = null;
      },
    });
  }

  function menuFor(event: MouseEvent | HTMLElement) {
    const { note } = map.topic;
    openMenu(event, topicMenu(map, actions, { edit: !readonly, follow: !!note && known.notes.has(note), paste: clipboard.topics.length > 0 }));
  }

  function oncontextmenu(event: MouseEvent) {
    // While writing, the browser's own menu has spelling and the like.
    if (writing && inControl(event)) return;
    const id = topicAt(event);
    if (id) map.select(id);
    menuFor(event);
  }
</script>

<div class="mindmap">
  <!-- The field in it takes the keys for all topics. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class={['board', { grabbed: viewport.panning || dragged }]}
    {@attach viewport.attach}
    {onpointerdown}
    {oncontextmenu}
    onmousedown={(e) => inControl(e) || e.preventDefault()}
    ondblclick={(e) => topicAt(e) && !inControl(e) && field.edit()}
  >
    <!-- First, because the title hands the keyboard to the first field it finds. -->
    <TopicField
      bind:this={field}
      {map}
      {viewport}
      place={here}
      line={setting(here.topic, here.depth).line}
      {readonly}
      {spelling}
      describedby={help}
      {oncommand}
      bind:focused
      bind:tall
    />
    <div class="surface" style:transform="translate({x}px, {y}px) scale({k})">
      <svg aria-hidden="true">
        <path d={branches(false)} />
        {#if moving.size}<path class="faded" d={branches(true)} />{/if}
      </svg>
      <div role="tree" aria-label="Mind map">
        {#each visible as one (one.id)}
          {#if !writing || one !== here}
            <TopicBox
              place={one}
              at={glide.at.get(one.id) ?? one}
              set={setting(one.topic, one.depth)}
              sign={signOf(one.topic.note)}
              selected={one === here}
              active={focused || touched}
              faded={moving.has(one.id)}
              onfold={() => map.fold(one.id)}
              onfollow={() => {
                map.select(one.id);
                follow();
              }}
            />
          {/if}
        {/each}
      </div>
      {#if hint}
        <svg class="hint" aria-hidden="true">
          <path d={hint.curve} />
          <rect x={hint.bar.x} y={hint.bar.y - 1.5} width={hint.bar.width} height="3" rx="1.5" />
          {#if dragged?.drop?.onto}
            <rect class="onto" x={hint.parent.x - 3} y={hint.parent.y - 3} width={hint.parent.width + 6} height={hint.parent.height + 6} rx="6" />
          {/if}
        </svg>
      {/if}
      {#if dragged}<TopicBox place={here} at={dragged.at} set={setting(here.topic, here.depth)} ghost />{/if}
      {#if map.bare && !readonly && !map.draft}
        <p style:top="{here.y + here.height + 18}px">
          Type to name the topic. {keys('Tab')} adds one inside the selected topic, {keys('Enter')} one after it.
        </p>
      {/if}
    </div>
  </div>

  <div class="bars">
    <Bar label="Topics">
      {#if !readonly}
        <IconButton icon="plus" label="Add a topic inside" shortcut="Tab" onclick={actions.inside} />
        <IconButton icon="palette" label="Colour" on={!!map.topic.color} onclick={(e) => openMenu(e.currentTarget as HTMLElement, coloursMenu(map))} />
        <IconButton icon="link-simple" label="Link a note" on={!!map.topic.note} onclick={actions.link} />
        <hr />
        <IconButton icon="arrow-u-up-left" label="Undo" shortcut="Mod+Z" disabled={!map.undo.canUndo} onclick={() => map.undo.undo()} />
        <IconButton icon="arrow-u-up-right" label="Redo" shortcut="Mod+Y" disabled={!map.undo.canRedo} onclick={() => map.undo.redo()} />
        <hr />
      {/if}
      <IconButton icon="dots-three" label="More" onclick={(e) => menuFor(e.currentTarget as HTMLElement)} />
    </Bar>
    <ZoomBar {viewport} />
  </div>

  <p class="hidden-label" id={help}>
    Arrow keys go from topic to topic. Enter adds a topic, Tab one inside, F2 edits, Space folds. Shift+Tab leaves the map.
  </p>
  <p class="hidden-label" aria-live="polite">{spoken}</p>
</div>

{#if linking}
  <Picker
    at={linking}
    label="Link a note"
    empty="No note has that title."
    find={findNotes}
    onpick={(note) => map.link(note.id, note.title)}
    onclose={() => (linking = null)}
  />
{/if}

<style>
  .mindmap {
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
  .grabbed {
    cursor: grabbing;
  }
  .surface {
    position: absolute;
    top: 0;
    left: 0;
    transform-origin: 0 0;
  }
  svg {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: visible;
    fill: color-mix(in oklch, var(--ink-3) 70%, var(--page));
    pointer-events: none;
  }
  .faded {
    opacity: 0.32;
  }
  .hint {
    z-index: 2;
    fill: var(--accent);
  }
  .onto {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
  }
  .surface p {
    position: absolute;
    left: -160px;
    width: 320px;
    color: var(--ink-3);
    text-align: center;
    text-wrap: balance;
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
  @media print {
    .bars {
      display: none;
    }
  }
</style>
