import { z } from 'zod';

import { changeJson, getJson } from '../../lib/api';
import type { LoadOptions } from '../../lib/api';
import type { HistoryRange } from '../../lib/metrics';

export const curveSchema = z.array(z.object({ celsius: z.number(), percent: z.number() }));

export const limitsSchema = z.object({
  min_points: z.number(),
  max_points: z.number(),
  min_celsius: z.number(),
  max_celsius: z.number(),
  min_percent: z.number(),
  full_speed_celsius: z.number(),
});

const planSchema = z.object({
  control: z.enum(['firmware', 'curve']),
  curve: curveSchema,
  fan_id: z.string().nullable(),
});

export const stateSchema = z.object({
  plan: planSchema,
  default_curve: curveSchema,
  firmware_curve: curveSchema.nullable(),
  limits: limitsSchema,
  fans: z.array(z.object({ id: z.string(), name: z.string(), rpm: z.number().nullable() })),
  fan_id: z.string().nullable(),
  is_controlling: z.boolean(),
  fault: z.string().nullable(),
  celsius: z.number().nullable(),
  average_celsius: z.number().nullable(),
  percent: z.number().nullable(),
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
      rpm: z.number().nullable(),
    }),
  ),
  retention_days: z.number(),
});

export type Plan = z.infer<typeof planSchema>;
export type CurvePoint = Plan['curve'][number];
export type CoolingState = z.infer<typeof stateSchema>;
export type Limits = CoolingState['limits'];
export type Fan = CoolingState['fans'][number];
export type CoolingHistory = z.infer<typeof historySchema>;
export type CoolingPoint = CoolingHistory['points'][number];
export type CoolingRange = 'recent' | HistoryRange;

export async function fetchCoolingHistory(
  range: CoolingRange,
  options?: LoadOptions,
): Promise<CoolingHistory> {
  return getJson(historySchema, `/cooling/history?range=${range}`, options);
}

export async function changePlan(plan: Plan): Promise<Plan> {
  return changeJson(planSchema, 'PUT', '/cooling/plan', plan);
}
