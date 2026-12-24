<script lang="ts">
  import { mediaUrl } from '../api';
  import { clothOf } from '../state/settings.svelte';

  interface Props {
    title: string;
    author?: string;
    color?: string | null;
    /** Hash of the cover picture. */
    picture?: string;
  }
  let { title, author, color, picture }: Props = $props();
</script>

<span class="cover" data-cloth={clothOf(color)}>
  {#if picture}
    <img src={mediaUrl(picture, 480)} alt="" />
  {:else}
    <span class="print">
      <span class="title">{title || 'Untitled book'}</span>
      {#if author}<span class="author">{author}</span>{/if}
    </span>
  {/if}
</span>

<style>
  .cover {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 11 / 16;
    overflow: hidden;
    border-radius: 1px 3px 3px 1px;
    background: var(--cloth);
    color: var(--cloth-ink);
    text-align: left;
    container-type: inline-size;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  /* Printed on the cloth, beside the hinge. */
  .print {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    margin-left: 7cqi;
    padding: 12cqi 8cqi 9cqi 8cqi;
    border-left: 1px solid color-mix(in oklab, var(--cloth-ink) 20%, var(--cloth));
    overflow-wrap: anywhere;
  }
  .title {
    display: -webkit-box;
    overflow: hidden;
    font: 480 max(13px, 11.5cqi) / 1.2 'Literata Variable', var(--cjk-serif), serif;
    text-wrap: balance;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 5;
    line-clamp: 5;
  }
  .author {
    font-size: max(10.5px, 6.6cqi);
    line-height: 1.3;
    color: color-mix(in oklab, var(--cloth-ink) 78%, var(--cloth));
  }
</style>
