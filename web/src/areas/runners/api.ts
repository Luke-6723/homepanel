import { z } from 'zod';

const jobSchema = z.object({
  name: z.string(),
  runner: z.string(),
  started_at: z.number(),
  finished_at: z.number().nullable(),
  result: z.enum(['running', 'succeeded', 'failed', 'canceled', 'interrupted', 'other']),
});

const runnerSchema = z.object({
  unit: z.string(),
  name: z.string(),
  status: z.enum(['stopped', 'offline', 'idle', 'busy']),
  job: jobSchema.nullable(),
  memory_bytes: z.number().nullable(),
  memory_peak_bytes: z.number().nullable(),
  memory_limit_bytes: z.number().nullable(),
  busy_threads: z.number().nullable(),
  memory_kills: z.number(),
});

export const stateSchema = z.object({
  now: z.number(),
  processor_threads: z.number(),
  runners: z.array(runnerSchema),
  jobs: z.array(jobSchema),
});

export type Job = z.infer<typeof jobSchema>;
export type Runner = z.infer<typeof runnerSchema>;
export type RunnersState = z.infer<typeof stateSchema>;
