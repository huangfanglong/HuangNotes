/** Steps back and forth. A step may talk to the library and so take a moment. */

export interface Step {
  undo: () => unknown;
  redo: () => unknown;
}

const MOST = 300;

export class Undo {
  #past = $state.raw<Step[]>([]);
  #future = $state.raw<Step[]>([]);
  #busy = false;

  get canUndo(): boolean {
    return this.#past.length > 0;
  }

  get canRedo(): boolean {
    return this.#future.length > 0;
  }

  /** Remembers something that was just done. */
  push(step: Step): void {
    this.#past = [...this.#past.slice(1 - MOST), step];
    this.#future = [];
  }

  /** The last step went on, so undoing both is one step. */
  extend(redo: Step['redo']): void {
    const last = this.#past.at(-1);
    if (!last) return;
    this.#past = [...this.#past.slice(0, -1), { undo: last.undo, redo }];
    this.#future = [];
  }

  /** Takes the last step back as if it had never been. */
  drop(): void {
    const last = this.#past.at(-1);
    this.#past = this.#past.slice(0, -1);
    last?.undo();
  }

  async undo(): Promise<void> {
    const step = this.#past.at(-1);
    if (!step || this.#busy) return;
    this.#past = this.#past.slice(0, -1);
    this.#future = [...this.#future, step];
    await this.#run(step, step.undo);
  }

  async redo(): Promise<void> {
    const step = this.#future.at(-1);
    if (!step || this.#busy) return;
    this.#future = this.#future.slice(0, -1);
    this.#past = [...this.#past, step];
    await this.#run(step, step.redo);
  }

  clear(): void {
    this.#past = [];
    this.#future = [];
  }

  /** While a step waits for the library, others would overtake it. */
  async #run(step: Step, work: () => unknown): Promise<void> {
    try {
      const done = work();
      if (!(done instanceof Promise)) return;
      this.#busy = true;
      await done;
    } catch (e) {
      // It would fail again.
      this.#past = this.#past.filter((s) => s !== step);
      this.#future = this.#future.filter((s) => s !== step);
      throw e;
    } finally {
      this.#busy = false;
    }
  }
}
