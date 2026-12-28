import { z } from 'zod';

import { changeJson, getJson } from '../../lib/api';
import type { LoadOptions } from '../../lib/api';
import type { HistoryRange } from '../../lib/metrics';
import { curveSchema, limitsSchema } from '../cooling/api';

const planSchema = z.object({
  control: z.enum(['card', 'curve']),
  curve: curveSchema,
  stops_when_cool: z.boolean(),
});

const readingSchema = z.object({
  celsius: z.number(),
  memory_used_bytes: z.number(),
  memory_total_bytes: z.number(),
  load_percent: z.number().nullable(),
  encoder_percent: z.number().nullable(),
  decoder_percent: z.number().nullable(),
  fan_percent: z.number().nullable(),
});

const programSchema = z.object({
  name: z.string(),
  work: z.array(z.enum(['graphics', 'compute'])),
  memory_bytes: z.number().nullable(),
});

export const stateSchema = z.object({
  card: z.object({ name: z.string(), has_fan_control: z.boolean() }).nullable(),
  problem: z.string().nullable(),
  plan: planSchema,
  default_curve: curveSchema,
  limits: limitsSchema,
  stop_margin_celsius: z.number(),
  lowest_turning_percent: z.number(),
  is_controlling: z.boolean(),
  fault: z.string().nullable(),
  reading: readingSchema.nullable(),
  average_celsius: z.number().nullable(),
  percent: z.number().nullable(),
  programs: z.array(programSchema),
});

const historySchema = z.object({
  from: z.number(),
  to: z.number(),
  seconds_per_point: z.number(),
  points: z.array(
    z.object({
      at: z.number(),
      average_celsius: z.number().nullable(),
      highest_celsius: z.number().nullable(),
      fan_percent: z.number().nullable(),
      load_percent: z.number().nullable(),
      memory_used_bytes: z.number().nullable(),
    }),
  ),
  retention_days: z.number(),
});

export type Plan = z.infer<typeof planSchema>;
export type Reading = z.infer<typeof readingSchema>;
export type Program = z.infer<typeof programSchema>;
export type GraphicsState = z.infer<typeof stateSchema>;
export type GraphicsHistory = z.infer<typeof historySchema>;
export type GraphicsPoint = GraphicsHistory['points'][number];

export async function fetchGraphicsHistory(
  range: HistoryRange,
  options?: LoadOptions,
): Promise<GraphicsHistory> {
  return getJson(historySchema, `/graphics/history?range=${range}`, options);
}

export async function changePlan(plan: Plan): Promise<Plan> {
  return changeJson(planSchema, 'PUT', '/graphics/plan', plan);
}
