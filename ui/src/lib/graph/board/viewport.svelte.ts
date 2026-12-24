/** The window onto a map: what it shows, and how wheel, fingers and keys move it. */
import type { Attachment } from 'svelte/attachments';
import { breakOff, drag } from './drag';
import { tween } from './motion';
import { between, centreOn, clamp, fit, reveal, toSurface, toWindow, wheelScale, zoomAt, type Box, type Point, type Size, type View } from './view';

/** Something dragged this near to the edge moves the view along. */
const EDGE = 40;
const FASTEST = 14;
/** What is brought into view also clears the bars at the edge. */
const MARGIN = 56;

/** Safari has events of its own for a pinch on a trackpad. */
interface GestureEvent extends UIEvent {
  scale: number;
  clientX: number;
  clientY: number;
}

type Client = Pick<MouseEvent, 'clientX' | 'clientY'>;

export class Viewport {
  view = $state.raw<View>({ x: 0, y: 0, k: 1 });
  size = $state.raw<Size>({ width: 0, height: 0 });
  panning = $state(false);

  #host: HTMLElement | null = null;
  /** The writer moved the view, so new content no longer may. */
  #theirs = false;
  #goal: View | null = null;
  #stop = () => {};
  #drifting = 0;
  #fingers = new Map<number, Point>();

  /**
   * `content` is all there is to see. If that would be smaller than `least` in
   * the window, it opens with `focus` in the middle instead.
   */
  constructor(
    readonly content: () => Box | null,
    readonly focus: () => Point,
    readonly least = 0.7,
  ) {}

  attach: Attachment<HTMLElement> = (host) => {
    this.#host = host;
    const listeners = new AbortController();
    const { signal } = listeners;
    const watch = new ResizeObserver(() => this.#resize(host));
    watch.observe(host);
    host.addEventListener('wheel', this.#wheel, { signal, passive: false });
    host.addEventListener('pointerdown', this.#touch, { signal, capture: true });
    host.addEventListener('pointermove', this.#pinch, { signal, capture: true });
    for (const name of ['pointerup', 'pointercancel'] as const) {
      addEventListener(name, (event) => this.#fingers.delete(event.pointerId), { signal, capture: true });
    }
    let start = 1;
    host.addEventListener('gesturestart', (event) => (event.preventDefault(), (start = this.view.k)), { signal });
    host.addEventListener('gesturechange', (event) => {
      event.preventDefault();
      if (this.#fingers.size) return;
      const gesture = event as GestureEvent;
      this.#take();
      this.view = zoomAt(this.view, this.#local(gesture), start * gesture.scale);
    }, { signal });
    return () => {
      listeners.abort();
      watch.disconnect();
      this.#stop();
      this.rest();
      this.#host = null;
    };
  };

  /** The place on the surface under a pointer. */
  under(event: Client): Point {
    return toSurface(this.view, this.#local(event));
  }

  /** Where a place on the surface is in the browser window, for menus. */
  outside(p: Point): Point {
    const box = this.#host?.getBoundingClientRect();
    const at = toWindow(this.view, p);
    return { x: at.x + (box?.left ?? 0), y: at.y + (box?.top ?? 0) };
  }

  /** Shows the content as it should look at first, until the writer moves it. */
  open(): void {
    const box = this.content();
    if (this.#theirs || !box || !this.size.width) return;
    const whole = fit(box, this.size);
    this.view = whole.k < this.least ? centreOn(this.focus(), this.size, Math.min(1, this.least * 1.4)) : whole;
  }

  fit(): void {
    const box = this.content();
    if (box) this.#glide(fit(box, this.size));
  }

  zoom(by: number): void {
    this.zoomTo((this.#goal ?? this.view).k * by);
  }

  /** Zooms around the middle of the window. */
  zoomTo(k: number): void {
    this.#glide(zoomAt(this.#goal ?? this.view, { x: this.size.width / 2, y: this.size.height / 2 }, k));
  }

  /** Brings something into view. `still` goes there at once. */
  show(box: Box, still = false): void {
    const from = this.#goal ?? this.view;
    const to = reveal(from, box, this.size, MARGIN);
    if (to !== from) this.#glide(to, still);
  }

  /** Keeps what is on screen in place when the surface itself is shifted. */
  shift(by: Point): void {
    this.#stop();
    this.#goal = null;
    this.view = { ...this.view, x: this.view.x + by.x * this.view.k, y: this.view.y + by.y * this.view.k };
  }

  centre(p: Point): void {
    this.#glide(centreOn(p, this.size, this.view.k));
  }

  /** Moves the view with a press on the ground. */
  grab(press: PointerEvent, click?: () => void): void {
    let last: Client = press;
    drag(press, {
      start: () => {
        this.#take();
        this.panning = true;
      },
      move: (event) => {
        this.#pan(event.clientX - last.clientX, event.clientY - last.clientY);
        last = event;
      },
      end: () => (this.panning = false),
      click,
    });
  }

  /** Call while dragging. Near the edge the view moves and `again` is called for each step. */
  drift(event: Client, again: () => void): void {
    this.rest();
    const at = this.#local(event);
    const speed = (p: number, length: number) => clamp((Math.max(0, EDGE - p) - Math.max(0, p - length + EDGE)) * 0.3, -FASTEST, FASTEST);
    const [x, y] = [speed(at.x, this.size.width), speed(at.y, this.size.height)];
    if (!x && !y) return;
    this.#drifting = requestAnimationFrame(() => {
      this.#take();
      this.#pan(x, y);
      again();
    });
  }

  rest(): void {
    cancelAnimationFrame(this.#drifting);
  }

  /** Takes the zoom shortcuts. True if the key was one. */
  key(event: KeyboardEvent): boolean {
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return false;
    if (event.key === '+' || event.key === '=') this.zoom(1.25);
    else if (event.key === '-') this.zoom(0.8);
    else if (event.key === '0') this.fit();
    else return false;
    event.preventDefault();
    return true;
  }

  #local(event: Client): Point {
    const box = this.#host?.getBoundingClientRect();
    return { x: event.clientX - (box?.left ?? 0), y: event.clientY - (box?.top ?? 0) };
  }

  #pan(x: number, y: number): void {
    this.view = { ...this.view, x: this.view.x + x, y: this.view.y + y };
  }

  /** The writer moves the view from here on. */
  #take(): void {
    this.#theirs = true;
    this.#goal = null;
    this.#stop();
  }

  #glide(to: View, still = false): void {
    // Before the window has a size there is no middle to go by.
    if (!this.size.width) return;
    this.#take();
    if (still) {
      this.view = to;
      return;
    }
    const from = this.view;
    this.#goal = to;
    this.#stop = tween((t) => {
      this.view = t === 1 ? to : between(from, to, t);
      if (t === 1) this.#goal = null;
    });
  }

  #resize(host: HTMLElement): void {
    const [width, height] = [host.clientWidth, host.clientHeight];
    // A hidden pane has no size. It comes back as it was.
    if (!width || !height) return;
    const before = this.size;
    this.size = { width, height };
    if (before.width) this.#pan((width - before.width) / 2, (height - before.height) / 2);
    this.open();
  }

  #wheel = (event: WheelEvent) => {
    event.preventDefault();
    this.#take();
    const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? this.size.height : 1;
    let [x, y] = [event.deltaX * unit, event.deltaY * unit];
    if (event.ctrlKey || event.metaKey) {
      this.view = zoomAt(this.view, this.#local(event), this.view.k * wheelScale(y));
      return;
    }
    if (event.shiftKey && !x) [x, y] = [y, 0];
    this.#pan(-x, -y);
  };

  #touch = (event: PointerEvent) => {
    if (event.pointerType !== 'touch') return;
    this.#fingers.set(event.pointerId, this.#local(event));
    if (this.#fingers.size > 1) breakOff();
  };

  #pinch = (event: PointerEvent) => {
    const before = this.#fingers.get(event.pointerId);
    if (!before) return;
    const now = this.#local(event);
    this.#fingers.set(event.pointerId, now);
    const other = [...this.#fingers].find(([id]) => id !== event.pointerId)?.[1];
    if (!other || this.#fingers.size !== 2) return;
    const reach = (p: Point) => Math.max(20, Math.hypot(p.x - other.x, p.y - other.y));
    this.#take();
    this.#pan((now.x - before.x) / 2, (now.y - before.y) / 2);
    this.view = zoomAt(this.view, { x: (now.x + other.x) / 2, y: (now.y + other.y) / 2 }, (this.view.k * reach(now)) / reach(before));
  };
}
