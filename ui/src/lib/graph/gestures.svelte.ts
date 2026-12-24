/** What the pointer does on a relation map while it is held down. */
import { drag } from './board/drag';
import type { Glide } from './board/glide.svelte';
import { around, holds, spanning, touches, type Box, type Point } from './board/view';
import type { Viewport } from './board/viewport.svelte';
import { snap, type Guide } from './map';
import type { RelationMap } from './relationmap.svelte';

export interface Item extends Box {
  id: string;
}

interface Around {
  map: RelationMap;
  viewport: Viewport;
  glide: Glide;
  items: () => Item[];
  /** Cards that can be related, in the order they are drawn. */
  cards: () => Item[];
  /** A line was drawn from one card to another. */
  ondraw: (from: string, to: string) => void;
}

/** Items line up with others from this many pixels away. */
const SNAP = 6;

export class Gestures {
  /** The next press on the ground draws a frame instead of moving the view. */
  framing = $state(false);
  frame = $state.raw<Box | null>(null);
  /** How far the selected items have been dragged so far. */
  lift = $state.raw<Point | null>(null);
  guides = $state.raw<Guide[]>([]);
  /** The relation that is being drawn, and the card it would end at. */
  reach = $state.raw<{ from: string; to: Point; over: string | null } | null>(null);

  constructor(readonly on: Around) {}

  /** Selects an item and drags all that are selected. */
  carry(event: PointerEvent, id: string, still: boolean): void {
    const { map, viewport, glide, items } = this.on;
    const more = event.shiftKey || event.ctrlKey || event.metaKey;
    const before = map.picked.has(id);
    if (more) map.toggle(id);
    else if (!before) map.pick([id]);
    const own = around(items().filter((one) => map.picked.has(one.id)));
    if (still || !own || !map.picked.has(id)) return;
    const others = items().filter((one) => !map.picked.has(one.id));
    const from = viewport.under(event);

    const move = (now: PointerEvent) => {
      const p = viewport.under(now);
      const by = { x: p.x - from.x, y: p.y - from.y };
      // Alt puts things exactly where they are let go.
      const lined = snap({ ...own, x: own.x + by.x, y: own.y + by.y }, now.altKey ? [] : others, SNAP / viewport.view.k);
      this.lift = { x: by.x + lined.by.x, y: by.y + lined.by.y };
      this.guides = lined.guides;
      viewport.drift(now, () => move(now));
    };
    drag(event, {
      move,
      end: (kept) => {
        viewport.rest();
        if (kept && this.lift) {
          glide.carry(map.picked, this.lift);
          map.move(this.lift);
        }
        this.lift = null;
        this.guides = [];
      },
      // The press might have begun to drag all of them. Let go, it was about this one.
      click: () => before && !more && map.pick([id]),
    });
  }

  /** Draws a relation from a card to wherever the pointer goes. */
  draw(event: PointerEvent, from: string): void {
    const { map, viewport, cards, ondraw } = this.on;
    const move = (now: PointerEvent) => {
      const to = viewport.under(now);
      const over = cards().findLast((card) => card.id !== from && holds(card, to, 4))?.id ?? null;
      this.reach = { from, to, over };
      viewport.drift(now, () => move(now));
    };
    drag(event, {
      move,
      end: (kept) => {
        viewport.rest();
        const to = this.reach?.over;
        this.reach = null;
        if (kept && to) ondraw(from, to);
      },
      click: () => map.pick([from]),
    });
  }

  /** Selects what a frame touches, with Shift on top of what was selected. */
  select(event: PointerEvent): void {
    const { map, viewport, items } = this.on;
    const from = viewport.under(event);
    const before = event.shiftKey ? [...map.picked] : [];
    drag(event, {
      move: (now) => {
        const frame = spanning(from, viewport.under(now));
        this.frame = frame;
        map.pick([...before, ...items().filter((one) => touches(one, frame)).map((one) => one.id)]);
      },
      end: (kept) => {
        this.frame = null;
        if (!kept) map.pick(before);
      },
      click: () => map.pick(before),
    });
  }
}
