<script lang="ts" module>
  import { mediaUrl } from '../api';
  import type { DocNode, Mark } from '../types';

  const TAGS: Record<string, string> = {
    paragraph: 'p',
    blockquote: 'blockquote',
    bulletList: 'ul',
    orderedList: 'ol',
    listItem: 'li',
    taskList: 'ul',
    taskItem: 'li',
    tableRow: 'tr',
    tableHeader: 'th',
    tableCell: 'td',
  };
  const MARKS: Record<string, string> = {
    bold: 'strong',
    italic: 'em',
    underline: 'u',
    strike: 's',
    code: 'code',
    subscript: 'sub',
    superscript: 'sup',
    highlight: 'mark',
  };
</script>

<script lang="ts">
  import Self from './StaticDoc.svelte';

  /** Shows a document that can't be edited, block by block. */
  let { node }: { node: DocNode } = $props();
</script>

{#snippet inline(text: string, marks: Mark[])}
  {#if marks.length}
    {const tag = $derived(MARKS[marks[0]!.type])}
    {#if tag}<svelte:element this={tag} data-color={tag === 'mark' ? marks[0]!.attrs?.color : undefined}>{@render inline(text, marks.slice(1))}</svelte:element>{:else}{@render inline(text, marks.slice(1))}{/if}
  {:else}{text}{/if}
{/snippet}

{#if node.type === 'text'}{@render inline(node.text ?? '', node.marks ?? [])}
{:else if node.type === 'hardBreak'}<br />
{:else if node.type === 'footnote'}<sup title={String(node.attrs?.text ?? '')}>*</sup>
{:else if node.type === 'horizontalRule'}<hr class="scene" />
{:else if node.type === 'noteEmbed'}<p class="quiet">An embedded note</p>
{:else if node.type === 'figure'}
  {const file = $derived(String(node.attrs?.file ?? ''))}
  <figure>
    {#if node.attrs?.media === 'image'}<img src={mediaUrl(file, 960)} alt={String(node.attrs.alt ?? '')} loading="lazy" />
    {:else}<p class="quiet">{node.attrs?.media === 'video' ? 'Video' : 'Sound'}</p>{/if}
    <figcaption>{#each node.content ?? [] as child, i (i)}<Self node={child} />{/each}</figcaption>
  </figure>
{:else if node.type === 'codeBlock'}<pre><code>{#each node.content ?? [] as child, i (i)}{child.text}{/each}</code></pre>
{:else if node.type === 'table'}
  <table><tbody>{#each node.content ?? [] as child, i (i)}<Self node={child} />{/each}</tbody></table>
{:else if node.type === 'heading'}
  <svelte:element this={`h${node.attrs?.level ?? 2}`}>{#each node.content ?? [] as child, i (i)}<Self node={child} />{/each}</svelte:element>
{:else if TAGS[node.type ?? '']}
  <svelte:element this={TAGS[node.type!]}>{#each node.content ?? [] as child, i (i)}<Self node={child} />{/each}</svelte:element>
{:else}{#each node.content ?? [] as child, i (i)}<Self node={child} />{/each}{/if}
