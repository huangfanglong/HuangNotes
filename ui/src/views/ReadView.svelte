<script lang="ts">
  import { call, mediaUrl } from '../lib/api';
  import { settings } from '../lib/state/settings.svelte';
  import { reason } from '../lib/api';
  import { workspace } from '../lib/state/workspace.svelte';
  import type { Reading } from '../lib/types';
  import { ask } from '../lib/ui/dialogs.svelte';
  import Button from '../lib/ui/Button.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import { reader } from './reader.svelte';

  let { id }: { id: string } = $props();

  let book = $state.raw<Reading | null>(null);
  let problem = $state('');
  let text = $state<HTMLElement>();

  function load() {
    problem = '';
    call<Reading>('book.read', { id }).then(
      (found) => (book = found),
      (e) => (problem = reason(e)),
    );
  }
  $effect(() => {
    load();
    return () => reader.stop();
  });

  /** The core writes `media:<hash>`; only the interface knows where files are. */
  const withFiles = (html: string) => html.replace(/media:([0-9a-f]{64})/g, (_, hash: string) => mediaUrl(hash, 1920));

  /** The first paragraph on screen, where reading aloud begins. */
  function inView(): HTMLElement[] {
    const all = [...(text?.querySelectorAll<HTMLElement>('h2, h3, h4, p, li, figcaption') ?? [])];
    const first = all.findIndex((e) => e.getBoundingClientRect().bottom > 120);
    return all.slice(Math.max(0, first));
  }

  function aloud() {
    if (reader.on) reader.stop();
    else reader.start(inView(), book?.language ?? 'en');
  }
</script>

<div class="tools">
  <IconButton icon="minus" label="Smaller text" onclick={() => settings.set('size', Math.max(13, settings.all.size - 1))} />
  <IconButton icon="plus" label="Larger text" onclick={() => settings.set('size', Math.min(32, settings.all.size + 1))} />
  {#if reader.available}
    <IconButton icon={reader.on ? 'pause' : 'speaker-high'} label={reader.on ? 'Stop reading aloud' : 'Read aloud from here'} on={reader.on} onclick={aloud} />
  {/if}
  <IconButton icon="printer" label="Print or save as PDF" onclick={() => print()} />
  <IconButton icon="export" label="Export" onclick={() => ask.exportNote(id)} />
</div>

<div class="page" data-scroller>
  {#if problem}
    <div class="problem">
      <p>{problem}</p>
      <Button onclick={() => (problem.includes('locked') ? ask.unlock(load) : load())}>{problem.includes('locked') ? 'Unlock' : 'Try again'}</Button>
    </div>
  {:else if book}
    <article
      bind:this={text}
      class="manuscript"
      lang={book.language}
      data-paragraphs={settings.paragraphs(true)}
      data-justify={settings.all.justify}
      style:--scene-break="'{book.sceneBreak.replace(/['\\]/g, '\\$&')}'"
    >
      <div class="titlepage">
        {#if book.cover}<img src={mediaUrl(book.cover, 960)} alt="Cover" />{/if}
        <h1>{book.title}</h1>
        {#if book.subtitle}<p class="subtitle">{book.subtitle}</p>{/if}
        {#if book.author}<p>{book.author}</p>{/if}
      </div>
      {#each book.parts as part, i (`${i} ${part.id}`)}
        <section data-part={part.id} class={{ chapter: part.title }}>
          {#if part.title}
            <svelte:element this={part.level > 1 ? 'h3' : 'h2'} class="heading">
              {part.title}
              <span class="edit"><IconButton icon="pencil-simple" size={16} label="Edit this chapter" onclick={() => workspace.open(part.id)} /></span>
            </svelte:element>
          {:else if i > 0}
            <hr class="scene" />
          {/if}
          <!-- Written by the core from the note's own structure, never taken over from a page. -->
          {@html withFiles(part.html)}
          {#if part.footnotes.length}
            <ol class="footnotes">
              {#each part.footnotes as note, n (n)}<li>{@html note}</li>{/each}
            </ol>
          {/if}
        </section>
      {:else}
        <p class="quiet">Nothing has been written yet.</p>
      {/each}
    </article>
  {/if}
</div>

<style>
  .tools {
    position: absolute;
    top: 66px;
    right: 14px;
    z-index: 3;
    display: grid;
    gap: 2px;
    /* They can lie on a picture as wide as the window. */
    border-radius: var(--r-2);
    background: var(--page);
  }
  .page {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    container-type: inline-size;
    scroll-padding-top: 24px;
  }
  article {
    padding: 8vh 0 30vh;
  }
  /* The gutter belongs to each part, because a chapter that is drawn only in
     view cuts off what sticks out of it, such as a wide picture. */
  article > * {
    padding-inline: var(--gutter);
  }
  .titlepage {
    display: grid;
    justify-items: center;
    gap: 0.3em;
    margin-bottom: 5em;
    text-align: center;
  }
  .titlepage img {
    max-width: min(320px, 70%);
    max-height: 62vh;
    margin-bottom: 1.6em;
  }
  .titlepage h1 {
    margin: 0;
    font-size: 2em;
  }
  .titlepage p {
    text-indent: 0 !important;
    color: var(--ink-2);
  }
  section {
    /* Chapters far from view cost nothing until they are near. */
    content-visibility: auto;
    contain-intrinsic-height: auto 3000px;
  }
  section.chapter {
    padding-top: 3.4em;
  }
  .heading {
    position: relative;
    margin: 0 0 1.5em;
    text-align: center;
  }
  h2.heading {
    font-size: 1.5em;
  }
  h3.heading {
    font-size: 1.25em;
  }
  .edit {
    position: absolute;
    right: 0;
    top: 50%;
    translate: 0 -50%;
    opacity: 0;
  }
  section:hover .edit,
  .edit:focus-within {
    opacity: 1;
  }
  article :global(.reading-aloud) {
    background: var(--tint);
    box-shadow: 0 0 0 0.35em var(--tint);
  }
  .footnotes {
    margin-top: 2.4em;
    padding-top: 0.9em;
    border-top: 1px solid var(--line);
    font-size: 0.82em;
    line-height: 1.5;
  }
  .problem {
    display: grid;
    justify-items: start;
    gap: 12px;
    max-width: 440px;
    margin: 22vh auto 0;
    padding: 0 24px;
    color: var(--ink-2);
  }
  @media print {
    .tools,
    .edit {
      display: none;
    }
    .page {
      overflow: visible;
      container-type: normal;
    }
    article,
    article > * {
      padding-inline: 0;
    }
    article {
      padding-block: 0;
      font-size: 11pt;
      line-height: 1.5;
      color: black;
    }
    article :global(figure) {
      margin-inline: 0 !important;
      break-inside: avoid;
    }
    .titlepage {
      break-after: page;
      padding-top: 24vh;
    }
    section {
      content-visibility: visible;
    }
    section.chapter:not(:nth-of-type(1)) {
      break-before: page;
    }
  }
</style>
