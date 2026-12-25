/** Light or dark, as chosen in the settings or by the system. */
import { settings } from './settings.svelte';

class Theme {
  #system = $state(false);

  constructor() {
    const system = globalThis.matchMedia?.('(prefers-color-scheme: dark)');
    if (!system) return;
    this.#system = system.matches;
    system.addEventListener('change', () => (this.#system = system.matches));
  }

  get dark(): boolean {
    const { theme } = settings.all;
    return theme === 'system' ? this.#system : theme === 'dark';
  }

  toggle(): void {
    settings.set('theme', this.dark ? 'light' : 'dark');
  }
}

export const theme = new Theme();
