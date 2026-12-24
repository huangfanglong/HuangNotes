/** Remembers which formulas read which cells, so a change can find them. */
import { contains, isCell, type Range } from './address';

/** Wider than the widest sheet, so a row and a column fit into one number. */
const STRIDE = 1 << 14;

export function keyOf(row: number, col: number): number {
  return row * STRIDE + col;
}

export function rowOf(key: number): number {
  return Math.floor(key / STRIDE);
}

export function colOf(key: number): number {
  return key % STRIDE;
}

interface Watched {
  range: Range;
  users: Set<number>;
}

/** Rows to a tile. Ranges are listed under every tile they touch. */
const TILE = 256;
/** Beyond this many tiles a range goes on the list that is always searched. */
const MOST_TILES = 64;

export class Users {
  #cells = new Map<number, Set<number>>();
  #ranges = new Map<string, Watched>();
  #tiles = new Map<number, Set<Watched>>();
  #large = new Set<Watched>();

  add(user: number, inputs: readonly Range[]): void {
    for (const range of inputs) {
      if (isCell(range)) {
        const key = keyOf(range.top, range.left);
        const users = this.#cells.get(key);
        if (users) users.add(user);
        else this.#cells.set(key, new Set([user]));
        continue;
      }
      const name = nameOf(range);
      let watched = this.#ranges.get(name);
      if (!watched) {
        watched = { range, users: new Set() };
        this.#ranges.set(name, watched);
        this.#file(watched, true);
      }
      watched.users.add(user);
    }
  }

  remove(user: number, inputs: readonly Range[]): void {
    for (const range of inputs) {
      if (isCell(range)) {
        const key = keyOf(range.top, range.left);
        const users = this.#cells.get(key);
        users?.delete(user);
        if (users?.size === 0) this.#cells.delete(key);
        continue;
      }
      const name = nameOf(range);
      const watched = this.#ranges.get(name);
      if (!watched) continue;
      watched.users.delete(user);
      if (watched.users.size === 0) {
        this.#ranges.delete(name);
        this.#file(watched, false);
      }
    }
  }

  #file(watched: Watched, add: boolean): void {
    const { top, left, bottom, right } = watched.range;
    const first = Math.floor(top / TILE);
    const last = Math.floor(bottom / TILE);
    if ((last - first + 1) * (right - left + 1) > MOST_TILES) {
      if (add) this.#large.add(watched);
      else this.#large.delete(watched);
      return;
    }
    for (let tile = first; tile <= last; tile++) {
      for (let col = left; col <= right; col++) {
        const key = keyOf(tile, col);
        const list = this.#tiles.get(key);
        if (add) {
          if (list) list.add(watched);
          else this.#tiles.set(key, new Set([watched]));
        } else {
          list?.delete(watched);
          if (list?.size === 0) this.#tiles.delete(key);
        }
      }
    }
  }

  /** The formulas that read a cell. One that reads it twice is listed twice. */
  of(key: number): number[] {
    const out: number[] = [];
    const row = rowOf(key);
    const col = colOf(key);
    const direct = this.#cells.get(key);
    if (direct) for (const user of direct) out.push(user);
    const collect = (watched: Watched) => {
      if (contains(watched.range, row, col)) for (const user of watched.users) out.push(user);
    };
    this.#tiles.get(keyOf(Math.floor(row / TILE), col))?.forEach(collect);
    this.#large.forEach(collect);
    return out;
  }
}

function nameOf(range: Range): string {
  return `${range.top},${range.left},${range.bottom},${range.right}`;
}
