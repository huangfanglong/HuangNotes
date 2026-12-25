<script lang="ts">
  import { lookStyle, type Look } from '../look';

  let { look, short = false }: { look: Look; short?: boolean } = $props();
</script>

<!-- Two paragraphs, with letters that not every font has. -->
<div class={['sample', 'manuscript', { short }]} style={lookStyle(look)} data-paragraphs={look.paragraphs} data-justify={look.justify} lang="en">
  {#if short}
    <p>The ferry left without her.</p>
    <p>“You could have waited,” she told the water. Đêm ấy trời đổ mưa. 雨下了一夜。</p>
  {:else}
    <p>The ferry left without her. She stood on the wet boards and counted the lamps along the far shore, eleven, twelve, until the fog took them one by one.</p>
    <p>“You could have waited,” she told the water. Đêm ấy trời đổ mưa. 雨下了一夜。</p>
  {/if}
</div>

<style>
  .sample {
    padding: 20px 24px;
    border: 1px solid var(--line);
    border-radius: var(--r-2);
    container-type: normal;
    overflow: hidden;
  }
  .short {
    padding: 10px 14px;
  }
</style>
