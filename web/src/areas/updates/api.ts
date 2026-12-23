import { z } from 'zod';

import { change, getJson } from '../../lib/api';
import type { LoadOptions } from '../../lib/api';

const softwareSchema = z.enum([
  'samba',
  'nfs_server',
  'docker',
  'mergerfs',
  'wireguard',
  'smartmontools',
]);

const scopeSchema = z.enum(['all', 'security']);

const overviewSchema = z.object({
  checked_at: z.number().nullable(),
  packages: z.array(
    z.object({
      name: z.string(),
      installed: z.string().nullable(),
      available: z.string(),
      is_security: z.boolean(),
    }),
  ),
  held_back: z.array(z.string()),
  reboot: z.object({ packages: z.array(z.string()) }).nullable(),
});

const runSchema = z.object({
  work: z.discriminatedUnion('type', [
    z.object({ type: z.literal('updates'), value: scopeSchema }),
    z.object({ type: z.literal('software'), value: softwareSchema }),
  ]),
  state: z.enum(['running', 'succeeded', 'failed', 'interrupted']),
  started_at: z.number(),
  finished_at: z.number().nullable(),
  kept_files: z.array(z.string()),
  output: z.string(),
});

/** Sent by the stream at `runPath`. */
export const runUpdateSchema = z.object({ run: runSchema.nullable() });
export const runPath = '/updates/run/live';

export type Software = z.infer<typeof softwareSchema>;
export type Scope = z.infer<typeof scopeSchema>;
export type UpdatesOverview = z.infer<typeof overviewSchema>;
export type PendingPackage = UpdatesOverview['packages'][number];
export type Run = z.infer<typeof runSchema>;

export const softwareNames: Record<Software, string> = {
  samba: 'Samba',
  nfs_server: 'the NFS server',
  docker: 'Docker',
  mergerfs: 'mergerfs',
  wireguard: 'WireGuard',
  smartmontools: 'smartmontools',
};

export async function fetchUpdates(options?: LoadOptions): Promise<UpdatesOverview> {
  return getJson(overviewSchema, '/updates', options);
}

export async function refreshLists(): Promise<void> {
  await change('POST', '/updates/refresh');
}

export async function installUpdates(scope: Scope): Promise<void> {
  await change('POST', '/updates/install', { scope });
}

export async function installSoftware(software: Software): Promise<void> {
  await change('POST', '/updates/software', { software });
}

export async function restartServer(): Promise<void> {
  await change('POST', '/updates/reboot');
}
