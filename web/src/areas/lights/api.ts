import { z } from 'zod';

import { changeJson, getJson } from '../../lib/api';
import type { LoadOptions } from '../../lib/api';

const choiceSchema = z.object({
  is_on: z.boolean(),
  effect: z.enum(['steady', 'breathing', 'flashing', 'color_cycle']),
  color: z.string(),
  brightness_percent: z.number(),
});

const stateSchema = z.object({
  has_controller: z.boolean(),
  choice: choiceSchema.nullable(),
  min_brightness_percent: z.number(),
  fault: z.string().nullable(),
});

export type Choice = z.infer<typeof choiceSchema>;
export type LightsState = z.infer<typeof stateSchema>;

export async function fetchLights(options?: LoadOptions): Promise<LightsState> {
  return getJson(stateSchema, '/lights', options);
}

export async function changeLights(choice: Choice): Promise<Choice> {
  return changeJson(choiceSchema, 'PUT', '/lights', choice);
}
