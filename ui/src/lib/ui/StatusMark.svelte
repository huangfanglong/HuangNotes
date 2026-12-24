<script lang="ts" module>
  import type { Status } from '../types';

  export const STATUSES: { value: Status; label: string }[] = [
    { value: 'idea', label: 'Idea' },
    { value: 'draft', label: 'First draft' },
    { value: 'revised', label: 'Revised' },
    { value: 'final', label: 'Final' },
  ];

  export function statusLabel(status: Status | null | undefined): string {
    return STATUSES.find((s) => s.value === status)?.label ?? 'No status';
  }
</script>

<script lang="ts">
  let { status, size = 12 }: { status: Status | null | undefined; size?: number } = $props();
</script>

<!-- The circle fills as the chapter ripens, so it reads without colour. -->
<svg width={size} height={size} viewBox="0 0 12 12" role="img" aria-label={statusLabel(status)}>
  {#if status === 'final'}
    <circle cx="6" cy="6" r="5.5" fill="currentColor" />
    <path d="M3.6 6.2 5.3 7.9 8.5 4.4" fill="none" stroke="var(--status-ground, var(--page))" stroke-width="1.4" />
  {:else}
    <circle cx="6" cy="6" r="4.9" fill="none" stroke="currentColor" stroke-width="1.2" stroke-dasharray={status === 'idea' ? '1.7 1.38' : undefined} />
    {#if status === 'draft'}<path d="M6 1.1a4.9 4.9 0 0 1 0 9.8z" fill="currentColor" />{/if}
    {#if status === 'revised'}<circle cx="6" cy="6" r="3.1" fill="currentColor" />{/if}
  {/if}
</svg>

<style>
  svg {
    display: block;
    flex: none;
  }
</style>
