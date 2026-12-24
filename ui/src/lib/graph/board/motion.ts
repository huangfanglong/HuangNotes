/**
 * Short movements that show where something went. All of them share one frame,
 * so that a drawing made from several of them never mixes two moments.
 */

const moving = new Set<(now: number) => void>();
const drawing = new Set<() => void>();
let frame = 0;

function wake(): void {
  if (!frame && moving.size + drawing.size) frame = requestAnimationFrame(next);
}

function next(now: number): void {
  frame = 0;
  try {
    for (const move of [...moving]) move(now);
    const draws = [...drawing];
    drawing.clear();
    for (const draw of draws) draw();
  } finally {
    wake();
  }
}

/** Draws once, in the next frame and after everything that moves has moved. */
export function inFrame(draw: () => void): void {
  // A hidden page gets no frames, but may still be looked at.
  if (document.hidden) return queueMicrotask(draw);
  drawing.add(draw);
  wake();
}

/** The token holds the time, and reduced motion sets it to next to nothing. */
function duration(): number {
  const text = getComputedStyle(document.documentElement).getPropertyValue('--calm').trim();
  return parseFloat(text) * (text.endsWith('ms') ? 1 : 1000) || 0;
}

/** Whether things should be where they belong at once. */
export function motionless(): boolean {
  return document.hidden || duration() < 20;
}

const ease = (t: number) => 1 - (1 - t) ** 4;

/**
 * Calls `step` with 0 to 1 until the time is up. The function it returns stops
 * the movement where it is.
 */
export function tween(step: (t: number) => void): () => void {
  if (motionless()) {
    step(1);
    return () => {};
  }
  const [start, time] = [performance.now(), duration()];
  const move = (now: number) => {
    const t = Math.min(1, Math.max(0, (now - start) / time));
    if (t === 1) moving.delete(move);
    step(ease(t));
  };
  moving.add(move);
  wake();
  return () => moving.delete(move);
}
