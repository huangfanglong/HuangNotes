<script lang="ts" module>
  import type { WritingDay } from '../lib/types';

  export interface Bar {
    day: string;
    added: number;
    removed: number;
    /** What the day added to the text; less than nothing counts as nothing. */
    net: number;
  }

  /** One bar a day, also for days without writing, the oldest first. */
  export function bars(days: WritingDay[], from: string, count: number): Bar[] {
    const out: Bar[] = [];
    const date = new Date(`${from}T12:00:00`);
    for (let i = 0; i < count; i++) {
      const day = [date.getFullYear(), date.getMonth() + 1, date.getDate()].map((n) => String(n).padStart(2, '0')).join('-');
      const found = days.filter((d) => d.day === day);
      const added = found.reduce((sum, d) => sum + d.added, 0);
      const removed = found.reduce((sum, d) => sum + d.removed, 0);
      out.push({ day, added, removed, net: Math.max(0, added - removed) });
      date.setDate(date.getDate() + 1);
    }
    return out;
  }

  /** A round number at or above the largest value. */
  export function ceiling(value: number): number {
    if (value <= 0) return 100;
    const size = 10 ** Math.floor(Math.log10(value));
    return [1, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10].map((n) => n * size).find((n) => n >= value)!;
  }
</script>

<script lang="ts">
  import { call, today } from '../lib/api';
  import { library } from '../lib/state/library.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { tip } from '../lib/ui/tip.svelte';
  import { number, plural } from '../lib/words';

  let { book }: { book: string } = $props();

  const DAYS = 30;
  let days = $state.raw<WritingDay[]>([]);

  $effect(() => {
    void library.revision;
    void call<WritingDay[]>('writing.days', { from: today(1 - DAYS), to: today() }).then(
      (found) => (days = found.filter((d) => d.book === book)),
      () => {},
    );
  });

  const all = $derived(bars(days, today(1 - DAYS), DAYS));
  const goal = $derived(settings.all.dailyGoal);
  const top = $derived(ceiling(Math.max(goal, ...all.map((b) => b.net))));
  const total = $derived(all.reduce((sum, b) => sum + b.net, 0));
  const active = $derived(all.filter((b) => b.net > 0).length);
  const date = new Intl.DateTimeFormat(undefined, { weekday: 'long', day: 'numeric', month: 'long' });
  const short = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short' });
  const at = (day: string) => new Date(`${day}T12:00:00`);
</script>

{#if total > 0}
  <section aria-labelledby="days">
    <h2 id="days">Words a day</h2>
    <p class="quiet">{plural(total, 'word')} on {plural(active, 'day')} in the last {DAYS}.</p>
    <div class="chart">
      <div class="plot">
        <span class="line top"><span class="numeral">{number(top)}</span></span>
        {#if goal && goal < top}<span class="line goal" style:bottom="{(goal / top) * 100}%"><span class="numeral">Goal {number(goal)}</span></span>{/if}
        <ol>
          {#each all as bar (bar.day)}
            <li {@attach tip(`${date.format(at(bar.day))}\n${plural(bar.net, 'word')}${bar.removed ? ` (${number(bar.added)} written, ${number(bar.removed)} taken out)` : ''}`)}>
              <span class="bar" style:height="{(bar.net / top) * 100}%"></span>
              <span class="hidden-label">{date.format(at(bar.day))}: {plural(bar.net, 'word')}</span>
            </li>
          {/each}
        </ol>
      </div>
      <p class="axis"><span>{short.format(at(all[0]!.day))}</span><span>Today</span></p>
    </div>
  </section>
{/if}

<style>
  h2 {
    font-size: var(--t-5);
  }
  .chart {
    margin-top: 18px;
    padding-right: 74px;
  }
  .plot {
    position: relative;
    height: 116px;
    border-bottom: 1px solid var(--line-strong);
  }
  .line {
    position: absolute;
    left: 0;
    right: 0;
    border-top: 1px solid var(--line);
  }
  .line.top {
    top: 0;
  }
  .line.goal {
    border-top: 1px dashed var(--ink-3);
  }
  .line span {
    position: absolute;
    left: calc(100% + 8px);
    translate: 0 -55%;
    font-size: var(--t-1);
    color: var(--ink-3);
    white-space: nowrap;
  }
  ol {
    position: relative;
    display: flex;
    height: 100%;
  }
  li {
    display: flex;
    flex: 1;
    align-items: flex-end;
    justify-content: center;
  }
  .bar {
    width: min(18px, calc(100% - 3px));
    border-radius: 3px 3px 0 0;
    background: color-mix(in oklab, var(--accent) 74%, var(--page));
  }
  li:hover .bar {
    background: var(--ink);
  }
  .axis {
    display: flex;
    justify-content: space-between;
    margin-top: 5px;
    font-size: var(--t-1);
    color: var(--ink-3);
  }
</style>
