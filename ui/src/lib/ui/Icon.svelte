<script lang="ts">
  import { shape } from '../icons';

  let { name, size = 18, label }: { name: string; size?: number; label?: string } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 256 256"
  fill="currentColor"
  role={label ? 'img' : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : 'true'}>{@html shape(name)}</svg
>

<style>
  svg {
    display: block;
    flex: none;
  }
</style>
