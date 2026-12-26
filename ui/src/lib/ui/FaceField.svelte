<script lang="ts">
  import { FACES, faceCss, faceName, fonts, ownFace, sameFace, type Face, type Installed, type OwnFace } from '../faces';
  import { attempt } from '../state/toasts.svelte';
  import Icon from './Icon.svelte';

  interface Props {
    /** None if what is selected is set in several. */
    face: Face | null;
    label: string;
    /** Typefaces that come with the app for this place only. */
    more?: OwnFace[];
    /** For the button. */
    class?: string;
    /** Shows a typeface in the text while it is only looked at in the list. */
    ontry: (face: Face | null) => void;
    onchoose: (face: Face) => void;
    onopen?: (open: boolean) => void;
  }
  let { face, label, more = [], class: kind = '', ontry, onchoose, onopen }: Props = $props();

  interface Entry {
    face: Face;
    name: string;
    native?: string;
    /** On this computer only, so far. */
    font?: Installed;
  }

  const id = $props.id();
  let button = $state<HTMLButtonElement>();
  let box = $state<HTMLElement>();
  let list = $state<HTMLElement>();
  let open = $state(false);
  let busy = $state(false);
  let query = $state('');
  let at = $state(-1);
  /** The line that shows in the text. A search moves the highlight without that. */
  let shown = -1;
  let installed = $state.raw<Installed[]>([]);
  let used = $state.raw<OwnFace[]>([]);
  /** The one in use when the list was opened, whatever is tried out meanwhile. */
  let before = $state.raw<Face | null>(null);
  const now = $derived(before ?? face);
  let timer: ReturnType<typeof setTimeout> | undefined;

  const included = $derived<Entry[]>([
    ...more.map((own) => ({ face: own, name: own.name })),
    ...Object.entries(FACES).map(([key, { name }]) => ({ face: key as Face, name })),
  ]);

  const groups = $derived.by(() => {
    const here = new Set(installed.map((font) => font.name));
    const words = query.trim().toLowerCase();
    const fits = ({ name, native }: Entry) => name.toLowerCase().includes(words) || !!native?.toLowerCase().includes(words);
    const all: { label: string; entries: Entry[] }[] = [
      { label: 'Included', entries: included },
      { label: 'From your other devices', entries: used.filter((own) => !here.has(own.name)).map((own) => ({ face: own, name: own.name })) },
      {
        label: 'On this computer',
        entries: installed.map((font) => ({ face: ownFace(font), name: font.name, native: font.native, font })),
      },
    ];
    return all.map((group) => ({ ...group, entries: group.entries.filter(fits) })).filter((group) => group.entries.length);
  });
  const entries = $derived(groups.flatMap((group) => group.entries));

  async function load() {
    const found = await attempt(() => Promise.all([fonts.installed(), fonts.used()]));
    if (!found) return;
    [installed, used] = found;
    if (!query) at = entries.findIndex((entry) => now && sameFace(entry.face, now));
    requestAnimationFrame(() => list?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'center' }));
  }

  /** The list lies above everything, below the button or, with more room there, over it. */
  function place() {
    const { left, right, top, bottom } = button!.getBoundingClientRect();
    const [above, below] = [top - 14, innerHeight - bottom - 14];
    const up = below < 300 && above > below;
    const width = Math.max(300, right - left);
    Object.assign(box!.style, {
      width: `${width}px`,
      left: `${Math.max(8, Math.min(left, innerWidth - width - 8))}px`,
      top: up ? 'auto' : `${bottom + 4}px`,
      bottom: up ? `${innerHeight - top + 4}px` : 'auto',
      maxHeight: `${Math.min(460, up ? above : below)}px`,
    });
  }

  function onbeforetoggle(event: ToggleEvent) {
    if (event.newState === 'open') {
      place();
      query = '';
      at = shown = -1;
      before = face;
      open = true;
      onopen?.(true);
      void load();
    } else {
      clearTimeout(timer);
      before = null;
      ontry(null);
      onopen?.(false);
    }
  }

  export function show() {
    if (!open) box?.showPopover();
  }

  function ontoggle(event: ToggleEvent) {
    if (event.newState === 'open') {
      box?.querySelector('input')?.focus();
      return;
    }
    // The focus goes back to the button, unless it was closed by a click on something else.
    const { activeElement, body } = document;
    if (activeElement === body || box?.contains(activeElement)) button?.focus();
    open = false;
  }

  function look(index: number, after: number) {
    at = shown = index;
    clearTimeout(timer);
    // Not every font the pointer passes on its way.
    timer = setTimeout(() => ontry(entries[index]?.face ?? null), after);
  }

  async function choose(entry: Entry | undefined) {
    if (!entry || busy) return;
    clearTimeout(timer);
    busy = true;
    const chosen = entry.font ? await attempt(() => fonts.take(entry.font!)) : entry.face;
    busy = false;
    if (chosen) onchoose(chosen);
    box?.hidePopover();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    const count = Math.max(1, entries.length);
    if (event.key === 'ArrowDown') look((at + 1) % count, 60);
    else if (event.key === 'ArrowUp') look((at + count - 1) % count, 60);
    else if (event.key === 'Enter') void choose(entries[at]);
    else return;
    event.preventDefault();
    list?.querySelectorAll('[role="option"]')[at]?.scrollIntoView({ block: 'nearest' });
  }
</script>

<button bind:this={button} type="button" class={['face', kind]} popovertarget={id} aria-label="{label}: {now ? faceName(now) : 'several'}">
  <span class="name" style:font-family={now && faceCss(now)}>{now ? faceName(now) : 'Several'}</span>
  <Icon name="caret-down" size={14} />
</button>

<div
  bind:this={box}
  {id}
  popover="auto"
  class={{ busy }}
  {onbeforetoggle}
  {ontoggle}
>
  {#if open}
    <input
      bind:value={query}
      oninput={() => ((at = query ? 0 : -1), (shown = -1))}
      {onkeydown}
      placeholder="Search fonts"
      role="combobox"
      aria-label={label}
      aria-expanded="true"
      aria-controls="{id}-list"
      aria-activedescendant={entries[at] ? `${id}-${at}` : undefined}
      spellcheck="false"
      autocomplete="off"
    />
    <div bind:this={list} id="{id}-list" class="list" role="listbox" aria-label={label}>
      {#each groups as group (group.label)}
        <p>{group.label}</p>
        {#each group.entries as entry (entry.name)}
          {const index = $derived(entries.indexOf(entry))}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div
            id="{id}-{index}"
            role="option"
            tabindex="-1"
            aria-selected={index === at}
            title={entry.name}
            onpointermove={(e) => (e.movementX || e.movementY) && index !== shown && look(index, 160)}
            onclick={() => choose(entry)}
          >
            <span class="sign">{#if now && sameFace(entry.face, now)}<Icon name="check" size={15} />{/if}</span>
            <span class="name" style:font-family={faceCss(entry.face)}>{entry.name}{#if entry.native}<span class="native">{entry.native}</span>{/if}</span>
          </div>
        {/each}
      {:else}
        <p>No font has that name.</p>
      {/each}
    </div>
  {/if}
</div>

<style>
  .face {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 34px;
    padding: 0 10px;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-2);
    background: var(--page);
    text-align: left;
  }
  .face:hover {
    background: var(--panel);
  }
  .name {
    flex: 1;
    overflow: hidden;
    font-size: 1rem;
    /* Fonts have very different heights. The lines have one. */
    line-height: 32px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  [popover] {
    position: fixed;
    inset: auto;
    margin: 0;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    color: var(--ink);
    box-shadow: var(--shadow);
    overflow: hidden;
  }
  [popover]:popover-open {
    display: flex;
    flex-direction: column;
  }
  .busy {
    cursor: progress;
  }
  input {
    height: 40px;
    flex: none;
    padding: 0 14px;
    border: 0;
    border-bottom: 1px solid var(--line);
    background: none;
  }
  input:focus-visible {
    outline: none;
  }
  input::placeholder {
    color: var(--ink-3);
  }
  .list {
    padding: 4px;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  [role='option'] {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 10px 0 6px;
    border-radius: var(--r-2);
    /* A font is only loaded once its line comes into view. */
    content-visibility: auto;
    contain-intrinsic-height: 32px;
  }
  [aria-selected='true'] {
    background: var(--tint);
  }
  .sign {
    width: 16px;
    flex: none;
    color: var(--ink-2);
  }
  .native {
    margin-left: 0.5em;
    color: var(--ink-3);
  }
  p {
    padding: 10px 10px 4px;
    font-size: var(--t-1);
    font-weight: 600;
    color: var(--ink-3);
  }
</style>
