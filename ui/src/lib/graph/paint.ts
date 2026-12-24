/** Draws notes and their connections on a canvas. */
import { noteIcon } from '../icons';
import type { GraphEdge } from '../types';
import type { Size, View } from './board/view';
import type { Dot, Line } from './force';
import { dotScale, type Fit, type Lettering } from './lettering';
import { iconPath, type Palette } from './palette';
import { arrow } from './routes';

export interface Scene {
  dots: Dot[];
  lettering: Lettering;
  view: View;
  size: Size;
  palette: Palette;
  /** The note under the pointer. */
  over: string | null;
  /** That note and its neighbours. The others step back by `dim`, from 0 to 1. */
  near: ReadonlySet<string>;
  dim: number;
  selected: string | null;
  /** The keyboard is with the map. */
  active: boolean;
}

/** Lines differ in their pattern first, so that nobody has to tell greys apart. */
export const STROKES: Record<GraphEdge['kind'], { dash: number[]; width: number; opacity: number }> = {
  relation: { dash: [], width: 1.5, opacity: 1 },
  link: { dash: [5, 4], width: 1.25, opacity: 0.85 },
  inside: { dash: [0, 5], width: 2, opacity: 0.6 },
};

const fonts = ({ text, small, family }: Palette) => ({ name: `400 ${text}px ${family}`, middle: `640 ${text}px ${family}`, label: `400 ${small}px ${family}` });

/** Measures and cuts texts with the canvas they will be drawn on. */
export function fitter(pen: CanvasRenderingContext2D, palette: Palette): Fit {
  const known = new Map<string, { text: string; width: number }>();
  const font = fonts(palette);
  return (which, text, most) => {
    const key = `${which}${most}${text}`;
    const before = known.get(key);
    if (before) return before;
    pen.font = font[which];
    const letters = [...text];
    let short = text;
    while (letters.length > 1 && pen.measureText(short).width > most) {
      letters.length -= Math.max(1, Math.floor(letters.length / 12));
      short = `${letters.join('').trimEnd()}…`;
    }
    const fitted = { text: short, width: pen.measureText(short).width };
    known.set(key, fitted);
    return fitted;
  };
}

const touching = (line: Line, id: string | null) => id !== null && (line.source.id === id || line.target.id === id);

export function paint(pen: CanvasRenderingContext2D, scene: Scene): void {
  const { dots, lettering, view, size, palette, over, near, dim, selected } = scene;
  const font = fonts(palette);
  const back = 1 - 0.78 * dim;
  const alphaOf = (line: Line) => STROKES[line.edge.kind].opacity * (over && !touching(line, over) ? back : 1);

  pen.clearRect(0, 0, size.width, size.height);
  pen.save();
  pen.translate(view.x, view.y);
  pen.lineJoin = 'round';
  pen.textBaseline = 'middle';
  pen.textAlign = 'center';

  for (const { line, route } of lettering.ways) {
    const { kind } = line.edge;
    const style = STROKES[kind];
    pen.globalAlpha = alphaOf(line);
    pen.strokeStyle = pen.fillStyle = touching(line, selected) ? palette.accent : kind === 'relation' ? palette.ink2 : palette.ink3;
    pen.lineWidth = style.width;
    pen.lineCap = kind === 'inside' ? 'round' : 'butt';
    pen.setLineDash(style.dash);
    pen.beginPath();
    pen.moveTo(route.from.x, route.from.y);
    pen.quadraticCurveTo(route.via.x, route.via.y, route.to.x, route.to.y);
    pen.stroke();
    if (kind !== 'relation') continue;
    pen.beginPath();
    for (const corner of arrow(route, 8)) pen.lineTo(corner.x, corner.y);
    pen.fill();
  }
  pen.setLineDash([]);

  for (const dot of dots) {
    pen.globalAlpha = over && !near.has(dot.id) ? back : 1;
    paintDot(pen, dot, view.k, palette, dot.id === selected ? (scene.active ? palette.accent : palette.ink3) : null);
  }

  /** On top of lines: the page shows around the letters. */
  const write = (text: string, x: number, y: number) => {
    pen.strokeStyle = palette.page;
    pen.lineWidth = 4;
    pen.strokeText(text, x, y);
    pen.fillText(text, x, y);
  };
  for (const { dot, text, at } of lettering.names) {
    pen.font = dot.note.depth ? font.name : font.middle;
    pen.globalAlpha = over && !near.has(dot.id) ? back : 1;
    pen.fillStyle = !dot.note.depth || dot.id === over || dot.id === selected ? palette.ink : palette.ink2;
    write(text, at.x, at.y);
  }
  pen.font = font.label;
  pen.fillStyle = palette.ink2;
  for (const { line, text, at } of lettering.labels) {
    pen.save();
    pen.globalAlpha = alphaOf(line);
    pen.translate(at.x, at.y);
    pen.rotate(at.angle);
    write(text, 0, 0);
    pen.restore();
  }
  pen.restore();
}

function paintDot(pen: CanvasRenderingContext2D, dot: Dot, k: number, palette: Palette, around: string | null): void {
  const { note } = dot;
  const [x, y, radius] = [dot.x * k, dot.y * k, dot.radius * dotScale(k)];
  const ring = (r: number, width: number, color: string) => {
    pen.beginPath();
    pen.arc(x, y, r, 0, 2 * Math.PI);
    pen.lineWidth = width;
    pen.strokeStyle = color;
    pen.stroke();
  };
  pen.beginPath();
  pen.arc(x, y, radius, 0, 2 * Math.PI);
  pen.fillStyle = note.depth ? palette.well : palette.tint;
  pen.fill();
  const cloth = note.color ? palette.cloths[note.color] : undefined;
  ring(radius, cloth ? 2.5 : 1.25, cloth ?? (note.depth ? palette.ink3 : palette.accent));
  if (around) ring(radius + 4, 2, around);

  const icon = note.locked ? 'lock-simple' : noteIcon(note);
  if (!icon || radius < 6) return;
  const side = radius * 1.2;
  pen.save();
  pen.translate(x - side / 2, y - side / 2);
  pen.scale(side / 256, side / 256);
  pen.fillStyle = palette.ink2;
  pen.fill(iconPath(icon));
  pen.restore();
}
