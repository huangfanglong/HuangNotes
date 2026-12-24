<script lang="ts">
  import type { Point } from './board/view';
  import { LABEL } from './cards';

  interface Props {
    id: string;
    text: string;
    /** The whole relation in words. */
    sentence: string;
    at: Point;
    picked: boolean;
  }
  let { id, text, sentence, at, picked }: Props = $props();
</script>

<!-- Without words it is still there for the keyboard. -->
<button
  type="button"
  class={{ picked, bare: !text }}
  data-relation={id}
  aria-label={sentence}
  style:max-width="{LABEL.widest}px"
  style:padding="0 {text ? LABEL.x : 0}px"
  style:font-size="var({LABEL.size})"
  style:line-height="{LABEL.line}px"
  style:transform="translate({at.x}px, {at.y}px) translate(-50%, -50%)">{text}</button
>

<style>
  button {
    position: absolute;
    top: 0;
    left: 0;
    overflow: hidden;
    border-radius: var(--r-1);
    background: var(--page);
    color: var(--ink-2);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  button:hover {
    color: var(--ink);
  }
  .picked {
    color: var(--accent);
  }
  .bare {
    width: 16px;
    height: 16px;
    background: none;
  }
</style>
