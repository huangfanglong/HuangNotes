/** Follows a press with a mouse, pen or finger until it is let go. */

export interface Drag {
  /** The pointer has moved far enough to mean it. */
  start?: () => void;
  move: (event: PointerEvent) => void;
  /** `kept` is false after Escape, a second finger or a lost window. */
  end: (kept: boolean) => void;
  /** It was let go where it was pressed. */
  click?: () => void;
}

const REACH = 4;

let under: (() => void) | null = null;

/** Gives up the drag that is under way. */
export function breakOff(): void {
  under?.();
}

export function drag(press: PointerEvent, on: Drag): void {
  // The second finger of a pinch.
  if (!press.isPrimary) return;
  breakOff();
  const held = press.currentTarget as Element;
  const listeners = new AbortController();
  let moving = false;

  const finish = (kept: boolean) => {
    listeners.abort();
    under = null;
    if (moving) on.end(kept);
  };
  under = () => finish(false);

  const listen = <K extends keyof WindowEventMap>(name: K, run: (event: WindowEventMap[K]) => void) =>
    addEventListener(name, run, { signal: listeners.signal, capture: true });

  listen('pointermove', (event) => {
    if (event.pointerId !== press.pointerId) return;
    if (!moving) {
      if (Math.hypot(event.clientX - press.clientX, event.clientY - press.clientY) < REACH) return;
      moving = true;
      // Not before, or a double click would no longer reach what was pressed.
      if (held.isConnected) held.setPointerCapture(press.pointerId);
      on.start?.();
    }
    on.move(event);
  });
  listen('pointerup', (event) => {
    if (event.pointerId !== press.pointerId) return;
    const clicked = !moving;
    finish(true);
    if (clicked) on.click?.();
  });
  listen('pointercancel', (event) => {
    if (event.pointerId === press.pointerId) finish(false);
  });
  listen('keydown', (event) => {
    if (event.key !== 'Escape' || !moving) return;
    event.preventDefault();
    event.stopPropagation();
    finish(false);
  });
  listen('blur', (event) => {
    if (event.target === window) finish(false);
  });
}
