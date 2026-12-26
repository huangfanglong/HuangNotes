/** Times the way people say them. */
import { plural } from './words';

const relative = new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' });
const clock = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' });
const day = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'long' });
const full = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'long', year: 'numeric' });

export function ago(ms: number, now = Date.now()): string {
  const minutes = Math.round((now - ms) / 60_000);
  if (minutes < 1) return 'just now';
  if (minutes < 60) return relative.format(-minutes, 'minute');
  if (minutes < 60 * 24 && new Date(ms).getDate() === new Date(now).getDate()) return `at ${clock.format(ms)}`;
  return dayOf(ms, now);
}

/** Today, yesterday, or the date. */
export function dayOf(ms: number, now = Date.now()): string {
  const start = (t: number) => new Date(t).setHours(0, 0, 0, 0);
  const days = Math.round((start(now) - start(ms)) / 86_400_000);
  if (days < 2) return relative.format(-days, 'day');
  return (new Date(ms).getFullYear() === new Date(now).getFullYear() ? day : full).format(ms);
}

/** How long something stays until its time is up. */
export function left(until: number, now = Date.now()): string | null {
  const days = Math.ceil((until - now) / 86_400_000);
  return days > 0 ? `${plural(days, 'day')} left` : null;
}

export function clockTime(ms: number): string {
  return clock.format(ms);
}

export function dateTime(ms: number): string {
  return `${full.format(ms)}, ${clock.format(ms)}`;
}
