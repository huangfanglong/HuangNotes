/**
 * The desktop window. Windows and Linux put no title bar on it, so the interface
 * draws the strip at the top and the buttons in it.
 */
import { invoke } from '@tauri-apps/api/core';
import type { Attachment } from 'svelte/attachments';
import { desktop } from './api';
import type { Settings } from './state/settings.svelte';
import { mac } from './ui/tip.svelte';

/** A Mac keeps its own title bar. */
export const frameless = desktop && !mac;

const current = async () => (await import('@tauri-apps/api/window')).getCurrentWindow();

class Frame {
  maximized = $state(false);
  /** What the pointer does on the button for the full size, where Windows takes its events. */
  pointer = $state<'out' | 'over' | 'down'>('out');
  #watching = false;

  async watch(): Promise<void> {
    if (!frameless || this.#watching) return;
    this.#watching = true;
    const window = await current();
    const look = async () => (this.maximized = await window.isMaximized());
    let timer: ReturnType<typeof setTimeout> | undefined;
    await window.onResized(() => {
      clearTimeout(timer);
      timer = setTimeout(look, 50);
    });
    await window.listen<Frame['pointer']>('maximize-button', (event) => (this.pointer = event.payload));
    await look();
  }

  minimize = async () => (await current()).minimize();
  toggle = async () => (await current()).toggleMaximize();
  close = async () => (await current()).close();
}

export const frame = new Frame();

/** Tells Windows where the button for the full size is, so that it can offer its layouts there. */
export const offersLayouts: Attachment<HTMLElement> = (button) => {
  const place = () => {
    const { x, y, width, height } = button.getBoundingClientRect();
    void invoke('place_maximize', { area: { x, y, width, height } });
  };
  const watch = new ResizeObserver(place);
  watch.observe(document.documentElement);
  return () => {
    watch.disconnect();
    void invoke('place_maximize', { area: null });
  };
};

/** The window behind the page, and what the system draws of it, follow the theme. */
export async function setWindowTheme(theme: Settings['theme']): Promise<void> {
  if (desktop) await invoke('set_theme', { theme });
}

/** Fills the screen with the app, or gives it back. */
export async function fillScreen(on: boolean): Promise<void> {
  if (desktop) {
    await (await current()).setFullscreen(on);
  } else if (on) {
    await document.documentElement.requestFullscreen();
  } else if (document.fullscreenElement) {
    await document.exitFullscreen();
  }
}
