import { z } from 'zod';

import { changeJson } from '../../lib/api';

const unitSchema = z.object({
  name: z.string(),
  kind: z.enum(['service', 'timer', 'socket', 'other']),
  description: z.string(),
  state: z.enum(['active', 'inactive', 'failed', 'changing']),
  detail: z.string(),
  startup: z.enum(['enabled', 'disabled', 'masked', 'fixed']),
  access: z.enum(['homepanel', 'reverse_proxy', 'ssh', 'network']).nullable(),
  next_run: z.number().nullable(),
  last_run: z.number().nullable(),
});

export const unitsSchema = z.array(unitSchema);
const outcomeSchema = z.object({ outcome: z.enum(['done', 'scheduled']) });

export type Unit = z.infer<typeof unitSchema>;
export type AccessRole = NonNullable<Unit['access']>;
export type Outcome = z.infer<typeof outcomeSchema>['outcome'];
export type UnitAction = 'start' | 'stop' | 'restart' | 'enable' | 'disable';

export async function changeUnit(
  unit: string,
  action: UnitAction,
  isAccessRiskAccepted: boolean,
): Promise<Outcome> {
  const path = `/services/units/${encodeURIComponent(unit)}/change`;
  const body = { action, is_access_risk_accepted: isAccessRiskAccepted };

  return (await changeJson(outcomeSchema, 'POST', path, body)).outcome;
}
