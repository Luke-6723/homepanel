import { z } from 'zod';

import { changeJson, getJson } from './api';
import type { LoadOptions } from './api';

export const liveReadingsSchema = z.object({
  uptime_seconds: z.number(),
  processor_threads: z.number(),
  processor_percent: z.number(),
  memory_used_bytes: z.number(),
  memory_total_bytes: z.number(),
  network_received: z.number(),
  network_sent: z.number(),
  disk_read: z.number(),
  disk_written: z.number(),
  temperatures: z.array(
    z.object({
      part: z.enum(['processor', 'graphics', 'memory', 'mainboard']),
      celsius: z.number(),
    }),
  ),
});

const averagesSchema = z.object({
  processor_percent: z.number(),
  memory_percent: z.number(),
  network_received: z.number(),
  network_sent: z.number(),
  disk_read: z.number(),
  disk_written: z.number(),
  processor_celsius: z.number().nullable(),
});

const historySchema = z.object({
  from: z.number(),
  to: z.number(),
  seconds_per_point: z.number(),
  points: z.array(averagesSchema.extend({ at: z.number() })),
  summary: z.object({ average: averagesSchema, highest: averagesSchema }).nullable(),
  retention_days: z.number(),
});

const retentionSchema = z.object({ days: z.number() });

export type LiveReadings = z.infer<typeof liveReadingsSchema>;
export type Part = LiveReadings['temperatures'][number]['part'];
export type Reading = keyof z.infer<typeof averagesSchema>;
export type History = z.infer<typeof historySchema>;
export type HistoryPoint = History['points'][number];
export type HistoryRange = 'hour' | 'day' | 'week' | 'month' | 'year';
export type Retention = z.infer<typeof retentionSchema>;

export async function fetchHistory(range: HistoryRange, options?: LoadOptions): Promise<History> {
  return getJson(historySchema, `/metrics/history?range=${range}`, options);
}

export async function fetchRetention(options?: LoadOptions): Promise<Retention> {
  return getJson(retentionSchema, '/metrics/retention', options);
}

/** A shorter period deletes history, so the server wants it confirmed, as in "7 days". */
export async function changeRetention(
  days: number,
  confirmation: string | null = null,
): Promise<Retention> {
  return changeJson(retentionSchema, 'PUT', '/metrics/retention', { days, confirmation });
}
