import type { BadgeVariant } from '../../components/ui/badge';
import type { Job } from './api';

const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

export const results: Record<Job['result'], { name: string; variant: BadgeVariant }> = {
  running: { name: 'Running', variant: 'info' },
  succeeded: { name: 'Succeeded', variant: 'success' },
  failed: { name: 'Failed', variant: 'error' },
  canceled: { name: 'Canceled', variant: 'neutral' },
  interrupted: { name: 'Interrupted', variant: 'warning' },
  other: { name: 'Finished', variant: 'neutral' },
};

export function formatDuration(seconds: number): string {
  const whole = Math.max(0, Math.round(seconds));
  if (whole < MINUTE) {
    return `${String(whole)} s`;
  }
  if (whole < HOUR) {
    return `${String(Math.floor(whole / MINUTE))} min ${String(whole % MINUTE)} s`;
  }

  return `${String(Math.floor(whole / HOUR))} h ${String(Math.floor((whole % HOUR) / MINUTE))} min`;
}

/** Only the largest unit, for example "2 min ago". */
export function formatAgo(seconds: number): string {
  if (seconds < MINUTE) {
    return 'just now';
  }
  if (seconds < HOUR) {
    return `${String(Math.floor(seconds / MINUTE))} min ago`;
  }
  if (seconds < DAY) {
    return `${String(Math.floor(seconds / HOUR))} h ago`;
  }

  return `${String(Math.floor(seconds / DAY))} d ago`;
}

export function tookText(job: Job, now: number): string {
  if (job.finished_at !== null) {
    return formatDuration(job.finished_at - job.started_at);
  }
  if (job.result === 'running') {
    return formatDuration(now - job.started_at);
  }

  return 'Unknown';
}
