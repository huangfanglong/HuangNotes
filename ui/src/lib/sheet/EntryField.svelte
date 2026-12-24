<!--
  @component
  A field to type into a cell: over the cell itself, or in the bar. The one over
  the cell always has the focus while the grid is used. It is empty and out of
  sight until something is typed, so no key is lost, whether it comes from a
  keyboard or from an input method.
-->
<script lang="ts">
  import { settings } from '../state/settings.svelte';
  import { press } from './keys';
  import { isFormula } from './lexer';
  import { copyCells, pasteFrom } from './transfer';
  import type { SheetView } from './view.svelte';

  interface Props {
    view: SheetView;
    /** Tells the two fields of a sheet from those of another one. */
    id: string;
    place: 'cell' | 'bar';
    label: string;
    /** Ids of the grid and of its selected cell, for screen readers. */
    controls?: string;
    active?: string;
    describedby?: string;
  }
  let { view, id, place, label, controls, active, describedby }: Props = $props();

  const { entry } = $derived(view);
  let field = $state.raw<HTMLTextAreaElement>()!;

  const text = $derived.by(() => {
    if (entry.open) return entry.text;
    void view.revision;
    const { row, col } = view.selection.active;
    return place === 'bar' ? view.sheet.text(row, col) : '';
  });

  let placed: object | null = null;
  $effect(() => {
    const { caret } = entry;
    // Setting the same text again would end what an input method is composing.
    if (field.value !== text) field.value = text;
    if (!caret || caret === placed || entry.field !== field) return;
    placed = caret;
    field.setSelectionRange(caret.at, caret.at);
  });

  function attach(node: HTMLTextAreaElement) {
    if (place === 'bar') return;
    view.hands = {
      focus: () => node.focus({ preventScroll: true }),
      clip: (what) => {
        node.focus({ preventScroll: true });
        // Browsers copy only when something is marked.
        node.value = ' ';
        node.select();
        document.execCommand(what);
        node.value = '';
      },
    };
    // WebKit asks this way whether it should offer to copy.
    const offer = (event: Event) => {
      if (!entry.open) event.preventDefault();
    };
    const names = ['beforecopy', 'beforecut', 'beforepaste'];
    for (const name of names) node.addEventListener(name, offer);
    return () => names.forEach((name) => node.removeEventListener(name, offer));
  }

  function oninput() {
    if (!entry.open && place === 'cell') entry.begin('', true);
    if (entry.open) entry.write(field.value);
  }

  function oncompositionstart() {
    entry.composing = true;
    if (!entry.open && place === 'cell') entry.begin('', true);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229) return;
    if (place === 'bar' && !entry.open) return;
    if (!press(view, event)) return;
    event.preventDefault();
    if (place === 'bar' && !entry.open) view.hands.focus();
  }

  function onfocus() {
    entry.field = field;
    view.focused = true;
    if (place === 'cell') return;
    if (entry.begin(null, false)) entry.caret = null;
    entry.quick = false;
  }

  function onblur(event: FocusEvent) {
    // Still active means that the whole window lost the focus.
    if (document.activeElement === field) return;
    view.focused = false;
    field.scrollTop = 0;
    const next = event.relatedTarget;
    if (next instanceof HTMLElement && next.dataset.entry === id) return;
    entry.commit();
  }

  function oncopy(event: ClipboardEvent) {
    if (place === 'bar' || entry.open || !event.clipboardData) return;
    event.preventDefault();
    copyCells(view, event.clipboardData, event.type === 'cut');
  }

  function onpaste(event: ClipboardEvent) {
    if (place === 'bar' || entry.open || view.readonly || !event.clipboardData) return;
    event.preventDefault();
    pasteFrom(view, event.clipboardData);
  }
</script>

<textarea
  bind:this={field}
  {@attach attach}
  data-entry={id}
  rows="1"
  readonly={view.readonly}
  aria-label={label}
  aria-describedby={describedby}
  aria-controls={controls}
  aria-activedescendant={entry.open ? undefined : active}
  autocomplete="off"
  autocapitalize="off"
  spellcheck={settings.all.spelling && !isFormula(text)}
  {oninput}
  {onkeydown}
  {onfocus}
  {onblur}
  {oncopy}
  oncut={oncopy}
  {onpaste}
  {oncompositionstart}
  oncompositionend={() => (entry.composing = false)}
  onpointerdown={() => (entry.quick = false)}
></textarea>

<style>
  textarea {
    display: block;
    margin: 0;
    border: 0;
    background: none;
    outline: none;
    resize: none;
    font: inherit;
    field-sizing: content;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
