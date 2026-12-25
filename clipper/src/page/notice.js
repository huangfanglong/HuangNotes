/** A few words in the corner of the page, for what was saved without the popup. */

const LIGHT = { page: 'oklch(0.966 0.0024 168)', ink: 'oklch(0.265 0.009 168)', line: 'oklch(0.77 0.009 168)', bad: 'oklch(0.47 0.12 25)' };
const DARK = { page: 'oklch(0.226 0.004 168)', ink: 'oklch(0.872 0.005 168)', line: 'oklch(0.435 0.009 168)', bad: 'oklch(0.74 0.105 25)' };

/** @type {HTMLElement | null} */
let host = null;
let timer = 0;

function dismiss() {
  host?.remove();
  host = null;
}

/**
 * Styles are set on the elements because the rules of a page may forbid a
 * style sheet, and its own must not reach in here.
 * @param {string} text
 * @param {'busy' | 'good' | 'bad'} kind
 */
export function notice(text, kind) {
  clearTimeout(timer);
  dismiss();
  const colors = matchMedia('(prefers-color-scheme: dark)').matches ? DARK : LIGHT;
  host = document.createElement('div');
  host.style.cssText = 'all: initial; position: fixed; top: 16px; right: 16px; z-index: 2147483647;';
  const panel = document.createElement('div');
  panel.style.cssText = `box-sizing: border-box; max-width: min(340px, calc(100vw - 32px)); padding: 10px 14px;
    border: 1px solid ${colors.line}; border-radius: 10px; background: ${colors.page};
    color: ${kind === 'bad' ? colors.bad : colors.ink}; box-shadow: 0 8px 28px -6px rgb(0 0 0 / 0.35);
    font: 14px/1.45 'Segoe UI', system-ui, sans-serif; overflow-wrap: anywhere;`;
  panel.setAttribute('role', kind === 'bad' ? 'alert' : 'status');
  panel.textContent = text;
  if (kind === 'bad') {
    const close = document.createElement('button');
    close.type = 'button';
    close.textContent = 'Close';
    close.style.cssText = `display: block; margin: 8px 0 0; padding: 4px 12px; border: 1px solid ${colors.line};
      border-radius: 6px; background: ${colors.page}; color: ${colors.ink}; font: inherit;`;
    close.addEventListener('click', dismiss);
    panel.append(close);
  }
  host.attachShadow({ mode: 'closed' }).append(panel);
  document.documentElement.append(host);
  // What went wrong stays until it is read.
  if (kind === 'good') timer = window.setTimeout(dismiss, 4000);
}
