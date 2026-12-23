import { z } from 'zod';

import { change, changeJson, getJson } from '../../lib/api';
import type { LoadOptions } from '../../lib/api';

const spaceSchema = z.object({ size: z.number(), used: z.number(), available: z.number() });

const diskSchema = z.object({
  name: z.string(),
  model: z.string().nullable(),
  serial: z.string().nullable(),
  size: z.number(),
  is_rotational: z.boolean(),
  contents: z.array(
    z.object({
      name: z.string(),
      size: z.number(),
      filesystem: z.string().nullable(),
      label: z.string().nullable(),
      mount_point: z.string().nullable(),
    }),
  ),
  refusal: z.string().nullable(),
  health: z.object({
    is_asleep: z.boolean(),
    failed_reads: z.number(),
    are_sectors_acknowledged: z.boolean(),
    reading: z
      .object({
        at: z.number(),
        verdict: z.enum(['passed', 'failing', 'unsupported']),
        celsius: z.number().nullable(),
        power_on_hours: z.number().nullable(),
        reallocated_sectors: z.number().nullable(),
        pending_sectors: z.number().nullable(),
      })
      .nullable(),
  }),
});

const filesystemSchema = z.object({
  mount_point: z.string(),
  device: z.string(),
  disk: z.string().nullable(),
  kind: z.string(),
  space: spaceSchema.nullable(),
  can_join_pool: z.boolean(),
});

const poolSchema = z.object({
  mount_point: z.string(),
  is_mounted: z.boolean(),
  is_missing: z.boolean(),
  space: spaceSchema.nullable(),
  members: z.array(
    z.object({
      path: z.string(),
      disk: z.string().nullable(),
      is_mounted: z.boolean(),
      space: spaceSchema.nullable(),
    }),
  ),
  create_policy: z.string(),
  minimum_free_bytes: z.number(),
  has_redundancy: z.boolean(),
  is_degraded: z.boolean(),
  is_missing_redundancy_acknowledged: z.boolean(),
  read_only_reason: z.string().nullable(),
});

const preparationSchema = z.object({
  disk: z.string(),
  serial: z.string(),
  mount_point: z.string(),
  pool: z.string().nullable(),
  step: z.enum(['check', 'partition', 'format', 'mount', 'add_to_pool']),
  is_finished: z.boolean(),
  error: z.string().nullable(),
  is_interrupted: z.boolean(),
});

export const overviewSchema = z.object({
  disks: z.array(diskSchema),
  filesystems: z.array(filesystemSchema),
  pools: z.array(poolSchema),
  degraded_raids: z.array(
    z.object({ name: z.string(), level: z.string(), missing_disks: z.number() }),
  ),
  preparation: preparationSchema.nullable(),
  can_read_health: z.boolean(),
});

const locationsSchema = z.array(
  z.object({ member: z.string(), path: z.string(), is_folder: z.boolean(), size: z.number() }),
);

export type Overview = z.infer<typeof overviewSchema>;
export type Disk = z.infer<typeof diskSchema>;
export type Reading = NonNullable<Disk['health']['reading']>;
export type Filesystem = z.infer<typeof filesystemSchema>;
export type Pool = z.infer<typeof poolSchema>;
export type Member = Pool['members'][number];
export type Preparation = z.infer<typeof preparationSchema>;
export type Space = z.infer<typeof spaceSchema>;
export type Location = z.infer<typeof locationsSchema>[number];

export interface PoolChange {
  create_policy?: string;
  minimum_free_bytes?: number;
}

interface PrepareRequest {
  disk: string;
  typed_serial: string;
  name: string;
  pool: string | null;
}

type Acknowledgement =
  | { fact: 'no_redundancy'; pool: string; is_acknowledged: boolean }
  | { fact: 'bad_sectors'; disk: string; is_acknowledged: boolean };

export async function fetchOverview(options?: LoadOptions): Promise<Overview> {
  return getJson(overviewSchema, '/storage', options);
}

export async function checkDisks(): Promise<void> {
  await change('POST', '/storage/check');
}

export async function locate(pool: string, path: string): Promise<Location[]> {
  return changeJson(locationsSchema, 'POST', '/storage/locate', { pool, path });
}

export async function changePool(pool: string, settings: PoolChange): Promise<void> {
  await change('POST', '/storage/pool', { pool, change: settings });
}

export async function addMember(pool: string, path: string): Promise<void> {
  await change('POST', '/storage/pool/add', { pool, path });
}

export async function removeMember(pool: string, path: string): Promise<void> {
  await change('POST', '/storage/pool/remove', { pool, path });
}

export async function prepareDisk(request: PrepareRequest): Promise<void> {
  await change('POST', '/storage/prepare', request);
}

export async function acknowledge(acknowledgement: Acknowledgement): Promise<void> {
  await change('POST', '/storage/acknowledge', acknowledgement);
}
