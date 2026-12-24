import { reason } from '../api';

export interface Toast {
  id: number;
  text: string;
  bad: boolean;
  action?: { label: string; run: () => unknown };
}

class Toasts {
  list = $state<Toast[]>([]);
  #next = 1;

  show(text: string, action?: Toast['action'], bad = false): void {
    const id = this.#next++;
    this.list = [...this.list.slice(-3), { id, text, bad, action }];
    // Long enough to read and to reach the button.
    setTimeout(() => this.close(id), action || bad ? 9000 : 4000);
  }

  error(error: unknown): void {
    this.show(reason(error), undefined, true);
  }

  close(id: number): void {
    this.list = this.list.filter((t) => t.id !== id);
  }
}

export const toasts = new Toasts();

/** Runs something the user asked for and shows why if it fails. */
export async function attempt<T>(work: () => Promise<T>): Promise<T | undefined> {
  try {
    return await work();
  } catch (e) {
    toasts.error(e);
    return undefined;
  }
}
