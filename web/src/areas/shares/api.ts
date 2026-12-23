import { z } from 'zod';

import { change, getJson } from '../../lib/api';
import type { LoadOptions } from '../../lib/api';

const shareSettingsSchema = z.object({
  path: z.string(),
  comment: z.string(),
  is_writable: z.boolean(),
  allows_guests: z.boolean(),
  is_visible: z.boolean(),
  valid_users: z.string(),
  other: z.array(z.object({ name: z.string(), value: z.string() })),
});

const exportSettingsSchema = z.object({
  path: z.string(),
  clients: z.array(z.object({ host: z.string(), is_writable: z.boolean(), options: z.string() })),
});

const overviewSchema = z.object({
  samba: z
    .object({
      is_running: z.boolean(),
      uses_registry: z.boolean(),
      file_revision: z.string(),
      registry_revision: z.string(),
      shares: z.array(
        z.object({
          store: z.enum(['file', 'registry']),
          name: z.string(),
          is_special: z.boolean(),
          settings: shareSettingsSchema,
        }),
      ),
      users: z.array(z.object({ username: z.string(), has_password: z.boolean() })),
    })
    .nullable(),
  nfs: z
    .object({
      is_running: z.boolean(),
      revision: z.string(),
      exports: z.array(
        z.object({
          file: z.string(),
          revision: z.string(),
          line: z.number(),
          defaults: z.string(),
          settings: exportSettingsSchema,
        }),
      ),
    })
    .nullable(),
});

export type SharesOverview = z.infer<typeof overviewSchema>;
export type Samba = NonNullable<SharesOverview['samba']>;
export type Share = Samba['shares'][number];
export type ShareSettings = Share['settings'];
export type OtherSetting = ShareSettings['other'][number];
export type ShareUser = Samba['users'][number];
export type Nfs = NonNullable<SharesOverview['nfs']>;
export type NfsExport = Nfs['exports'][number];
export type ExportSettings = NfsExport['settings'];
export type ExportClient = ExportSettings['clients'][number];

export async function fetchShares(options?: LoadOptions): Promise<SharesOverview> {
  return getJson(overviewSchema, '/shares', options);
}

function revisionOf(samba: Samba, share: Share): string {
  if (share.store === 'file') {
    return samba.file_revision;
  }

  return samba.registry_revision;
}

/** Changes `share`, or creates one called `name` without it. */
export async function saveShare(
  samba: Samba,
  share: Share | null,
  name: string,
  settings: ShareSettings,
): Promise<void> {
  if (share === null) {
    await change('POST', '/shares/samba', { revision: samba.registry_revision, name, settings });
    return;
  }

  const revision = revisionOf(samba, share);
  await change('PUT', '/shares/samba', { store: share.store, revision, name: share.name, settings });
}

export async function removeShare(samba: Samba, share: Share): Promise<void> {
  const revision = revisionOf(samba, share);

  await change('DELETE', '/shares/samba', { store: share.store, revision, name: share.name });
}

export async function turnOnRegistry(samba: Samba): Promise<void> {
  await change('POST', '/shares/samba/registry', { revision: samba.file_revision });
}

export async function setSambaPassword(username: string, password: string): Promise<void> {
  await change('PUT', '/shares/samba/password', { username, password });
}

/** Changes `known`, or creates a new export without it. */
export async function saveExport(
  nfs: Nfs,
  known: NfsExport | null,
  settings: ExportSettings,
): Promise<void> {
  if (known === null) {
    await change('POST', '/shares/nfs', { revision: nfs.revision, export: settings });
    return;
  }

  const { revision, line } = known;
  await change('PUT', '/shares/nfs', { revision, line, export: settings });
}

export async function removeExport({ revision, line }: NfsExport): Promise<void> {
  await change('DELETE', '/shares/nfs', { revision, line });
}
