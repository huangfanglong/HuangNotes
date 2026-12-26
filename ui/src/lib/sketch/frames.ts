/**
 * Frames in sketches. They fit around what they are drawn around and stay so when it
 * changes, and they can have a line of their own.
 */
import type { ExcalidrawElement, ExcalidrawFrameElement } from '@excalidraw/excalidraw/element/types';
import type { AppState } from '@excalidraw/excalidraw/types';

type Frame = ExcalidrawFrameElement;
type Box = readonly [left: number, top: number, right: number, bottom: number];

export interface Line {
  color: string;
  width: number;
}

/** What can be changed in a frame. */
export type FrameChange = Partial<Line> & { fit?: boolean | undefined };

/** What a frame keeps besides what the tool knows. */
interface Own {
  /** No is an answer, too: then someone wants it to be larger or smaller. */
  fit?: boolean;
  /** Its colour and thickness were chosen. See vite.config.ts for how they are drawn. */
  line?: true;
}

/** What is needed of the tool. */
export interface Tool {
  getCommonBounds(elements: readonly ExcalidrawElement[]): Box;
  mutateElement(element: ExcalidrawElement, changes: object): unknown;
}

/** How the tool draws all frames. */
export const PLAIN: Line = { color: '#bbb', width: 2 };
/** Between the line and everything but pictures. */
const MARGIN = 12;
/** On the screen. A frame is drawn by hand, and may miss an edge by this. */
const NEAR = 16;

export const isFrame = (one: ExcalidrawElement): one is Frame => one.type === 'frame';
const own = (frame: Frame): Own => frame.customData ?? {};
export const fits = (frame: Frame): boolean => own(frame).fit === true;
export const lineOf = (frame: Frame): Line => (own(frame).line ? { color: frame.strokeColor, width: frame.strokeWidth } : PLAIN);

const boxOf = ({ x, y, width, height }: Frame): Box => [x, y, x + width, y + height];
const same = (a: Box, b: Box): boolean => a.every((side, i) => Math.abs(side - b[i]!) < 0.01);
const holds = (a: Box, b: Box): boolean => a[0] <= b[0] && a[1] <= b[1] && a[2] >= b[2] && a[3] >= b[3];
const meets = (a: Box, b: Box): boolean => a[0] < b[2] && a[1] < b[3] && a[2] > b[0] && a[3] > b[1];
const grown = ([left, top, right, bottom]: Box, by: number): Box => [left - by, top - by, right + by, bottom + by];
const middle = ([left, top, right, bottom]: Box): Box => [(left + right) / 2, (top + bottom) / 2, (left + right) / 2, (top + bottom) / 2];

/** The tool only takes in what is inside to the last digit, so there is a trace more. */
const place = ([left, top, right, bottom]: Box) => ({ x: left, y: top, width: right - left + 1e-6, height: bottom - top + 1e-6 });

const isLine = (one: ExcalidrawElement) => one.type === 'arrow' || one.type === 'line';

/** An arrow from something in a frame to something outside of it. */
function leadsOut(one: ExcalidrawElement, box: Box): boolean {
  const ends = 'points' in one ? [one.points[0], one.points.at(-1)] : [];
  return ends.some((end) => end && !holds(box, [one.x + end[0], one.y + end[1], one.x + end[0], one.y + end[1]]));
}

/** Texts in boxes and at arrows go where those go. */
const isLabel = (one: ExcalidrawElement) => one.type === 'text' && one.containerId !== null;

function put<T>(lists: Map<string, T[]>, name: string, one: T): void {
  const list = lists.get(name);
  if (list) list.push(one);
  else lists.set(name, [one]);
}

export class Frames {
  /** Chosen last, and so for the next frame that is drawn. */
  next: Line | undefined;
  /** Where each frame was, and where it belonged. */
  #seen = new Map<string, { at: Box; around: Box | null }>();
  /** Frames that are only selected as long as what fills them is dragged. */
  #along = new Set<string>();

  constructor(readonly tool: Tool) {}

  /** Another device changed the sketch, and its frames with it. */
  forget(): void {
    this.#seen.clear();
  }

  /** Pictures touch the line. Everything else has a margin, unless it lies on a picture. */
  around(inside: readonly ExcalidrawElement[], width: number): Box | null {
    const boxes = inside.map((one) => this.tool.getCommonBounds([one]));
    const pictures = boxes.filter((_, i) => inside[i]!.type === 'image');
    const others = boxes.filter((box, i) => inside[i]!.type !== 'image' && !pictures.some((picture) => holds(picture, box)));
    const all = [...pictures, ...others.map((box) => grown(box, MARGIN + width / 2))];
    if (!all.length) return null;
    return all.reduce((a, b) => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])]);
  }

  /** What was meant by a frame that was drawn here. */
  #meant(frame: Frame, elements: readonly ExcalidrawElement[], zoom: number): ExcalidrawElement[] {
    const box = boxOf(frame);
    const parts = new Map<string, ExcalidrawElement[]>();
    for (const one of elements) {
      if (one.isDeleted || one.locked || one.frameId || isFrame(one) || isLabel(one)) continue;
      put(parts, one.groupIds.at(-1) ?? one.id, one);
    }
    const all = [...parts.values()];
    if (Math.max(frame.width, frame.height) * zoom < NEAR / 2) {
      // Only a click, which is enough for a picture or a text.
      return all.findLast(([one]) => (one!.type === 'image' || one!.type === 'text') && holds(this.tool.getCommonBounds([one!]), box)) ?? [];
    }
    return all.filter((part) => {
      const bounds = this.tool.getCommonBounds(part);
      return holds(grown(box, NEAR / zoom), bounds) && holds(box, middle(bounds));
    }).flat();
  }

  /**
   * The pointer was let go. Right after this the tool looks what is in a frame that was
   * drawn or sized, and remembers it all as one step.
   */
  released(elements: readonly ExcalidrawElement[], state: AppState): void {
    const drawn = state.newElement;
    if (drawn && isFrame(drawn)) {
      const meant = this.#meant(drawn, elements, state.zoom.value);
      if (meant.length) this.#fit(drawn, meant);
    } else if (state.isResizing) {
      for (const frame of elements) {
        if (!isFrame(frame) || !state.selectedElementIds[frame.id]) continue;
        const held = elements.filter((one) => one.frameId === frame.id && meets(boxOf(frame), this.tool.getCommonBounds([one])));
        const more = this.#meant(frame, elements, state.zoom.value);
        // It was drawn over something else as well. Otherwise it is to have this size.
        if (more.length && own(frame).fit !== false) this.#fit(frame, [...held, ...more]);
        else if (fits(frame) && !same(boxOf(frame), this.#seen.get(frame.id)?.at ?? boxOf(frame))) this.#keep(frame, { fit: false });
      }
    }
  }

  /** The menu has put a frame around what was selected. */
  wrapped(elements: readonly ExcalidrawElement[], before: readonly ExcalidrawElement[]): void {
    const known = new Set(before.map(({ id }) => id));
    for (const frame of elements) {
      if (!isFrame(frame) || known.has(frame.id)) continue;
      this.tool.mutateElement(frame, { strokeColor: PLAIN.color });
      if (this.next) this.#line(frame, this.next);
      this.#fit(frame, elements.filter((one) => one.frameId === frame.id));
    }
  }

  #keep(frame: Frame, more: Own): void {
    this.tool.mutateElement(frame, { customData: { ...frame.customData, ...more } });
  }

  #fit(frame: Frame, inside: readonly ExcalidrawElement[]): void {
    const box = this.around(inside, lineOf(frame).width);
    this.tool.mutateElement(frame, { ...(box && place(box)), customData: { ...frame.customData, fit: true } });
  }

  /**
   * What starts in a frame belongs to it, and the tool cuts it off at the edge. Arrows
   * that lead out, and what is drawn across the edge of a picture, don't stay in.
   */
  #letGo(all: ExcalidrawElement[], at: Box, width: number, drawn: AppState['newElement']): ExcalidrawElement[] {
    const others = this.around(all.filter((one) => !isLine(one) && !isLabel(one)), width);
    const picture = all.some((one) => one.type === 'image');
    const out = new Set(
      all.filter((one) => {
        // One between two things that are in the frame stays, even while they are moved.
        if (isLine(one)) return leadsOut(one, at) && (others ? leadsOut(one, others) : one.id === drawn?.id);
        return picture && one.id === drawn?.id && !holds(at, this.tool.getCommonBounds([one]));
      }).map(({ id }) => id),
    );
    if (!out.size) return all;
    return all.filter((one) => {
      const stays = !out.has(one.id) && !(isLabel(one) && out.has((one as { containerId: string }).containerId));
      if (!stays) this.tool.mutateElement(one, { frameId: null });
      return stays;
    });
  }

  /**
   * Called after every change. Returns what is to be selected instead, if that is
   * something else: what fills its frame is dragged together with it.
   */
  follow(elements: readonly ExcalidrawElement[], state: AppState): Record<string, true> | undefined {
    const { newElement: drawn, selectedElementIds: selected, selectedElementsAreBeingDragged: dragged } = state;
    if (drawn && isFrame(drawn) && this.next && !own(drawn).line) this.#line(drawn, this.next);

    const inside = new Map<string, ExcalidrawElement[]>();
    for (const one of elements) if (one.frameId && !one.isDeleted) put(inside, one.frameId, one);
    for (const frame of elements) {
      if (!isFrame(frame) || frame.isDeleted) continue;
      // The pipette and "Paste styles" of the tool don't know that a frame has a line of its own.
      if (!own(frame).line && frame.strokeColor !== PLAIN.color) this.#line(frame, { color: frame.strokeColor, width: PLAIN.width });
      if (!fits(frame) || (state.isResizing && selected[frame.id])) continue;

      const all = inside.get(frame.id) ?? [];
      if (dragged) {
        const whole = all.length && all.every((one) => selected[one.id] || isLabel(one));
        // The tool moves a frame with all that is in it, and the arrows that lead there.
        if (whole && !selected[frame.id]) this.#along.add(frame.id);
        continue;
      }

      const at = boxOf(frame);
      const held = this.#letGo(all, at, lineOf(frame).width, drawn);
      const around = this.around(held, lineOf(frame).width);
      const before = this.#seen.get(frame.id);
      if (around && before && !same(at, around)) {
        const changed = !before.around || !same(before.around, around);
        if (changed) this.tool.mutateElement(frame, place(around));
        // Given a size in another way, such as by numbers.
        else if (!same(before.at, at)) this.#keep(frame, { fit: false });
      }
      this.#seen.set(frame.id, { at: boxOf(frame), around });
    }

    const along = [...this.#along];
    if (dragged) return along.some((id) => !selected[id]) ? { ...selected, ...Object.fromEntries(along.map((id) => [id, true as const])) } : undefined;
    this.#along.clear();
    return along.length ? Object.fromEntries(Object.entries(selected).filter(([id]) => !along.includes(id))) : undefined;
  }

  #line(frame: Frame, { color, width }: Line): void {
    this.tool.mutateElement(frame, { strokeColor: color, strokeWidth: width, customData: { ...frame.customData, line: true } });
  }

  /** What changes in a frame with another line, or when it is to fit or not. */
  changes(frame: Frame, elements: readonly ExcalidrawElement[], { fit = own(frame).fit, ...line }: FrameChange): Partial<Pick<Frame, 'x' | 'y' | 'width' | 'height' | 'strokeColor' | 'strokeWidth' | 'customData'>> {
    const { color, width } = { ...lineOf(frame), ...line };
    const chosen = own(frame).line || line.color !== undefined || line.width !== undefined;
    const box = fit ? this.around(elements.filter((one) => one.frameId === frame.id && !one.isDeleted), width) : null;
    return {
      ...(box && place(box)),
      ...(chosen && { strokeColor: color, strokeWidth: width }),
      customData: { ...frame.customData, ...(fit !== undefined && { fit }), ...(chosen && { line: true }) },
    };
  }
}

/** "Wrap selection in frame" gives frames another colour than the tool draws them in. */
export function plain<T extends ExcalidrawElement>(elements: readonly T[]): T[] {
  return elements.map((one) => (isFrame(one) && !own(one).line && one.strokeColor !== PLAIN.color ? { ...one, strokeColor: PLAIN.color } : one));
}
