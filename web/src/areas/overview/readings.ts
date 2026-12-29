import { countOf, formatBytes } from '../../lib/format';
import type { HistoryRange } from '../../lib/metrics';

const BYTES_PER_MIB = 1024 ** 2;
const MIB_PER_GIB = 1024;
const BYTES_PER_GIB = 1024 ** 3;
const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const moment = new Intl.DateTimeFormat(undefined, {
  month: 'short',
  day: 'numeric',
  hour: 'numeric',
  minute: '2-digit',
});
const date = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' });

export function formatPercent(percent: number): string {
  return `${percent.toFixed(0)}%`;
}

export function formatCelsius(celsius: number): string {
  return `${celsius.toFixed(0)} °C`;
}

export function formatRate(bytesPerSecond: number): string {
  return `${formatBytes(bytesPerSecond)}/s`;
}

/** Memory is sold in binary units, unlike disks. */
export function formatMemory(bytes: number): string {
  return `${(bytes / BYTES_PER_GIB).toFixed(1)} GiB`;
}

/** For values that are often below one GiB. */
export function formatSmallMemory(bytes: number): string {
  const mebibytes = bytes / BYTES_PER_MIB;
  if (mebibytes < MIB_PER_GIB) {
    return `${mebibytes.toFixed(0)} MiB`;
  }

  return formatMemory(bytes);
}

export function formatUptime(seconds: number): string {
  const days = Math.floor(seconds / DAY);
  const hours = Math.floor((seconds % DAY) / HOUR);
  const minutes = Math.floor((seconds % HOUR) / MINUTE);
  if (days > 0) {
    return `${countOf(days, 'day', 'days')} ${String(hours)} h`;
  }
  if (hours > 0) {
    return `${String(hours)} h ${String(minutes)} min`;
  }

  return `${String(minutes)} min`;
}

/** The time of a point. Points that cover a whole day only get the date. */
export function formatPointTime(at: number, secondsPerPoint: number): string {
  if (secondsPerPoint >= DAY) {
    return date.format(at * 1000);
  }

  return moment.format(at * 1000);
}

interface RangeOption {
  range: HistoryRange;
  name: string;
  /** Offered only when history is kept for longer than the range before it. */
  offeredAboveDays: number;
}

const rangeOptions: RangeOption[] = [
  { range: 'hour', name: 'Last hour', offeredAboveDays: 0 },
  { range: 'day', name: 'Last 24 hours', offeredAboveDays: 0 },
  { range: 'week', name: 'Last 7 days', offeredAboveDays: 1 },
  { range: 'month', name: 'Last 30 days', offeredAboveDays: 7 },
  { range: 'year', name: 'Last 12 months', offeredAboveDays: 30 },
];

export function rangesFor(retentionDays: number): RangeOption[] {
  return rangeOptions.filter((option) => retentionDays > option.offeredAboveDays);
}

/** The next round number of the form 1, 2 or 5 times a power of ten. */
export function roundUp(value: number): number {
  const power = 10 ** Math.floor(Math.log10(value));
  const factor = [1, 2, 5].find((candidate) => candidate * power >= value) ?? 10;

  return factor * power;
}
