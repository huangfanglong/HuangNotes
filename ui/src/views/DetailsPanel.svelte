<script lang="ts">
  import { openOutside } from '../lib/api';
  import type { NoteSession } from '../lib/state/session.svelte';
  import { CLOTHS, clothOf } from '../lib/state/settings.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import { dateTime } from '../lib/time';
  import type { Meta } from '../lib/types';
  import Field from '../lib/ui/Field.svelte';
  import Swatches from '../lib/ui/Swatches.svelte';
  import Toggle from '../lib/ui/Toggle.svelte';
  import { STATUSES } from '../lib/ui/StatusMark.svelte';
  import { number } from '../lib/words';

  let { session }: { session: NoteSession } = $props();
  const note = $derived(session.note!);
  const meta = $derived(session.meta);
  const book = $derived(note.kind === 'book');
  const inBook = $derived(note.places.some((path) => path.some((c) => c.kind === 'book')));
  const chapter = $derived(session.chapter);
  /** Kept out by a note above, so the switch here would change nothing. */
  const outsideAbove = $derived(note.places.every((path) => path.some((c) => c.outside)));

  const LANGUAGES = [
    ['en', 'English'],
    ['vi', 'Tiếng Việt'],
    ['zh-Hans', '简体中文'],
    ['zh-Hant', '繁體中文'],
    ['ja', '日本語'],
    ['ko', '한국어'],
    ['fr', 'Français'],
    ['de', 'Deutsch'],
    ['es', 'Español'],
    ['pt', 'Português'],
  ];

  const text = (name: keyof Meta) => (event: Event) => {
    const value = (event.currentTarget as HTMLInputElement | HTMLTextAreaElement).value.trim();
    if (value !== (meta[name] ?? '')) void session.set({ [name]: value || null });
  };
  const list = (name: 'tags' | 'aliases') => (event: Event) => {
    const field = event.currentTarget as HTMLInputElement;
    const items = [...new Set(field.value.split(',').map((t) => t.trim()).filter(Boolean))];
    field.value = items.join(', ');
    void session.set({ [name]: items.length ? items : null });
  };
  const goal = (event: Event) => {
    const field = event.currentTarget as HTMLInputElement;
    const words = Number(field.value.replace(/\D/g, ''));
    field.value = words ? number(words) : '';
    void session.set({ goal: words || null });
  };

  /** Headings of a long text, for getting around in it. */
  const headings = $derived.by(() => {
    void session.words;
    const editor = workspace.pane.editor;
    const out: { text: string; level: number; pos: number }[] = [];
    editor?.state.doc.forEach((node, pos) => {
      if (node.type.name === 'heading') out.push({ text: node.textContent, level: node.attrs.level, pos });
    });
    return out;
  });

  function go(pos: number) {
    const editor = workspace.pane.editor;
    editor?.commands.setTextSelection(pos + 1);
    (editor?.view.nodeDOM(pos) as HTMLElement | null)?.scrollIntoView({ block: 'start', behavior: 'smooth' });
  }
</script>

<div class="fields">
  {#if book}
    <Field label="Subtitle"><input value={meta.subtitle ?? ''} onchange={text('subtitle')} /></Field>
    <Field label="Author"><input value={meta.author ?? ''} onchange={text('author')} /></Field>
    <Field label="Language" help="For hyphens, spelling and the voice that reads aloud.">
      <select value={meta.language ?? 'en'} onchange={(e) => session.set({ language: e.currentTarget.value })}>
        {#each LANGUAGES as [value, label] (value)}<option {value}>{label}</option>{/each}
      </select>
    </Field>
    <Field label="Description" help="Goes into the e-book."><textarea rows="4" value={meta.description ?? ''} onchange={text('description')}></textarea></Field>
    <Field label="Between scenes" help="Printed where a scene ends. Leave it empty for blank space.">
      <input
        value={meta.sceneBreak ?? '* * *'}
        onchange={(e) => session.set({ sceneBreak: e.currentTarget.value === '* * *' ? null : e.currentTarget.value })}
      />
    </Field>
    <Field label="How the book is built">
      <select
        value={meta.parts === undefined ? '' : String(meta.parts)}
        onchange={(e) => session.set({ parts: e.currentTarget.value ? e.currentTarget.value === 'true' : null })}
      >
        <option value="">Told by the titles</option>
        <option value="false">Chapters, with scenes inside</option>
        <option value="true">Parts, with chapters inside</option>
      </select>
    </Field>
    <div>
      <span class="name">Cover without a picture</span>
      <Swatches label="Colour of the cover" kind="cloth" names={CLOTHS} value={clothOf(meta.color)} onchoose={(color) => session.set({ color })} />
    </div>
  {:else}
    {#if chapter}
      <Field label="What happens"><textarea rows="4" value={meta.synopsis ?? ''} onchange={text('synopsis')}></textarea></Field>
      <div class="pair">
        <Field label="Status">
          <select value={meta.status ?? ''} onchange={(e) => session.set({ status: (e.currentTarget.value || null) as Meta['status'] | null })}>
            <option value="">None</option>
            {#each STATUSES as { value, label } (value)}<option {value}>{label}</option>{/each}
          </select>
        </Field>
        <Field label="Goal in words"><input class="numeral" inputmode="numeric" value={meta.goal ? number(meta.goal) : ''} onchange={goal} /></Field>
      </div>
      <div class="pair">
        <Field label="Point of view"><input value={meta.pointOfView ?? ''} onchange={text('pointOfView')} /></Field>
        <Field label="When in the story"><input value={meta.storyTime ?? ''} onchange={text('storyTime')} /></Field>
      </div>
      <Toggle
        checked={meta.untitled !== true}
        label="Print the title"
        help="Turn it off for a working title."
        onchange={(on) => session.set({ untitled: on ? null : true })}
      />
    {:else}
      <Field label="Summary"><textarea rows="3" value={meta.synopsis ?? ''} onchange={text('synopsis')}></textarea></Field>
      <Field label="Other names" help="Separated by commas. Texts that use one show up under Links.">
        <input value={(meta.aliases ?? []).join(', ')} onchange={list('aliases')} />
      </Field>
    {/if}
    <Field label="Tags" help="Separated by commas."><input value={(meta.tags ?? []).join(', ')} onchange={list('tags')} /></Field>
    {#if inBook && !outsideAbove}
      <Toggle
        checked={meta.include !== false}
        label="Part of the manuscript"
        help="Off for people, places and research. It goes for everything inside as well."
        onchange={(on) => session.set({ include: on ? null : false })}
      />
    {/if}
    {#if meta.url}
      <div>
        <span class="name">Source</span>
        <button type="button" class="link" onclick={() => openOutside(meta.url!)}>{meta.url}</button>
      </div>
    {/if}
  {/if}

  {#if headings.length > 1}
    <div>
      <span class="name">Headings</span>
      <ul>
        {#each headings as h (h.pos)}
          <li style:padding-left="{(h.level - 1) * 12}px"><button type="button" onclick={() => go(h.pos)}>{h.text || 'Untitled'}</button></li>
        {/each}
      </ul>
    </div>
  {/if}

  <dl>
    {#if note.places.length > 1}
      <dt>Places</dt>
      <dd>
        {#each note.places as path, i (i)}
          <button type="button" class="link" onclick={() => (path.length ? workspace.open(path.at(-1)!.id) : undefined)}>
            {path.map((c) => c.title).join(' / ') || 'Top level'}
          </button>
        {/each}
      </dd>
    {/if}
    <dt>Created</dt>
    <dd>{dateTime(note.createdAt)}</dd>
    <dt>Last edited</dt>
    <dd>{dateTime(note.editedAt)}</dd>
    {#if note.kind === 'text'}
      <dt>Characters</dt>
      <dd class="numeral">{number(session.chars)}</dd>
    {/if}
  </dl>
</div>

<style>
  .fields {
    display: grid;
    gap: 16px;
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  .name {
    display: block;
    margin-bottom: 6px;
    font-size: var(--t-2);
    font-weight: 560;
  }
  .link {
    display: block;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 0.18em;
  }
  li button {
    width: 100%;
    padding: 4px 6px;
    margin-left: -6px;
    border-radius: var(--r-1);
    text-align: left;
    color: var(--ink-2);
  }
  li button:hover {
    background: var(--well);
    color: var(--ink);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 5px 14px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
    font-size: var(--t-2);
  }
  dt {
    color: var(--ink-3);
  }
  dd {
    min-width: 0;
  }
</style>
