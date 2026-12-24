/** Arranges the cards of a map once, with related ones next to each other. */
import { forceLink, forceManyBody, forceSimulation, forceX, forceY, type SimulationNodeDatum } from 'd3-force';
import { clamp, type Box, type Point, type Size } from './board/view';

/** Here x and y are the middle of the card, which is what the forces work on. */
interface Card extends SimulationNodeDatum, Size {
  id: string;
  x: number;
  y: number;
  /** Stays where it is, and cards keep off it. */
  fixed: boolean;
}

interface Relation {
  from: string;
  to: string;
  label: string;
}

const GAP = 44;

/** How far cards keep from each other. Between related ones the labels need room. */
function gaps(cards: Card[], relations: Relation[]): Size[][] {
  const index = new Map(cards.map((card, i) => [card.id, i]));
  const out = cards.map(() => cards.map(() => ({ width: GAP, height: GAP })));
  for (const { from, to, label } of relations) {
    const [i, j] = [index.get(from), index.get(to)];
    if (i === undefined || j === undefined) continue;
    const gap = out[Math.min(i, j)]![Math.max(i, j)]!;
    gap.width = Math.max(gap.width, clamp(label.length * 7 + 60, 100, 220));
    gap.height = gap.height === GAP ? 84 : gap.height + 28;
  }
  return out;
}

/** Pushes cards apart that are closer than the gap, by the shorter way. */
function apart(cards: Card[], between: Size[][]): () => void {
  return () => {
    for (const [i, a] of cards.entries()) {
      for (let j = i + 1; j < cards.length; j++) {
        const [b, gap] = [cards[j]!, between[i]![j]!];
        if (a.fixed && b.fixed) continue;
        const [dx, dy] = [b.x + b.vx! - a.x - a.vx!, b.y + b.vy! - a.y - a.vy!];
        const [x, y] = [(a.width + b.width) / 2 + gap.width - Math.abs(dx), (a.height + b.height) / 2 + gap.height - Math.abs(dy)];
        if (x <= 0 || y <= 0) continue;
        const share = a.fixed ? 0 : b.fixed ? 1 : 0.5;
        if (x < y) {
          const push = x * (dx < 0 ? -1 : 1);
          a.vx! -= push * share;
          b.vx! += push * (1 - share);
        } else {
          const push = y * (dy < 0 ? -1 : 1);
          a.vy! -= push * share;
          b.vy! += push * (1 - share);
        }
      }
    }
  };
}

/** Moves cards off the lines between others, which would seem to end at them. */
function clear(cards: Card[], links: [Card, Card][]): (alpha: number) => void {
  return (alpha) => {
    for (const [a, b] of links) {
      const [dx, dy] = [b.x - a.x, b.y - a.y];
      for (const card of cards) {
        if (card === a || card === b || card.fixed) continue;
        const along = clamp(((card.x - a.x) * dx + (card.y - a.y) * dy) / (dx * dx + dy * dy || 1), 0, 1);
        const [x, y] = [card.x - a.x - dx * along, card.y - a.y - dy * along];
        const away = Math.hypot(x, y) || 1;
        // Half the card as seen from the line, and some air.
        const half = (Math.abs(x) * card.width + Math.abs(y) * card.height) / (2 * away) + 26;
        if (away >= half) continue;
        const push = ((half - away) / away) * 0.7 * Math.sqrt(alpha);
        card.vx! += x * push;
        card.vy! += y * push;
        for (const end of [a, b]) {
          if (end.fixed) continue;
          end.vx! -= (x * push) / 3;
          end.vy! -= (y * push) / 3;
        }
      }
    }
  };
}

/** New middles for the cards. They stay where they were as a whole and keep off `fixed`. */
export function tidy(boxes: (Box & { id: string })[], relations: Relation[], fixed: Box[] = []): Map<string, Point> {
  if (!boxes.length) return new Map();
  const card = ({ x, y, width, height }: Box, id: string, still: boolean): Card => {
    const middle = { x: x + width / 2, y: y + height / 2 };
    return { id, width, height, fixed: still, ...middle, ...(still ? { fx: middle.x, fy: middle.y } : {}) };
  };
  const cards = boxes.map((box) => card(box, box.id, false));
  const all = [...cards, ...fixed.map((box, i) => card(box, `fixed ${i}`, true))];
  const mean = (axis: 'x' | 'y') => cards.reduce((sum, one) => sum + one[axis], 0) / cards.length;
  const [x, y] = [mean('x'), mean('y')];
  const byId = new Map(cards.map((one) => [one.id, one]));
  const links = relations.flatMap<[Card, Card]>(({ from, to }) => {
    const [a, b] = [byId.get(from), byId.get(to)];
    return a && b ? [[a, b]] : [];
  });
  const simulation = forceSimulation(all)
    .stop()
    .alphaDecay(0.02)
    .force('links', forceLink<Card, { source: Card; target: Card }>(links.map(([source, target]) => ({ source, target }))).distance(280))
    .force('space', forceManyBody<Card>().strength((one) => (one.fixed ? 0 : -2200)).distanceMax(1200))
    .force('x', forceX<Card>(x).strength(0.05))
    .force('y', forceY<Card>(y).strength(0.09));
  // Cards have to pass each other to unfold, so they get their size only then.
  simulation.tick(120);
  simulation.force('clear', clear(cards, links)).force('apart', apart(all, gaps(all, relations))).alpha(0.7).tick(260);
  const [left, top] = fixed.length ? [0, 0] : [x - mean('x'), y - mean('y')];
  return new Map(cards.map((one) => [one.id, { x: Math.round(one.x + left), y: Math.round(one.y + top) }]));
}
