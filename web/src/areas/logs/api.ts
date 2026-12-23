import { z } from 'zod';

import { getJson } from '../../lib/api';
import type { LoadOptions } from '../../lib/api';

export const priorities = [
  'emergency',
  'alert',
  'critical',
  'error',
  'warning',
  'notice',
  'info',
  'debug',
] as const;

const logEntrySchema = z.object({
  cursor: z.string(),
  at: z.number(),
  priority: z.enum(priorities),
  source: z.string(),
  unit: z.string().nullable(),
  message: z.string(),
  is_shortened: z.boolean(),
});

export const logEntriesSchema = z.array(logEntrySchema);
const logPageSchema = z.object({ entries: logEntriesSchema, has_more: z.boolean() });

export type LogEntry = z.infer<typeof logEntrySchema>;
export type LogPage = z.infer<typeof logPageSchema>;

export async function fetchLogPage(
  query: URLSearchParams,
  before?: string,
  options?: LoadOptions,
): Promise<LogPage> {
  return getJson(logPageSchema, logPath('/logs', query, before), options);
}

/** `from` is the entry to continue from. */
export function logPath(path: string, query: URLSearchParams, from?: string): string {
  const complete = new URLSearchParams(query);
  if (from !== undefined) {
    complete.set('from', from);
  }
  if (complete.size === 0) {
    return path;
  }

  return `${path}?${complete.toString()}`;
}
