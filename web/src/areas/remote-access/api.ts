import { z } from 'zod';

import { change, changeJson, getJson } from '../../lib/api';
import type { LoadOptions } from '../../lib/api';

const endpointSchema = z.object({ host: z.string(), port: z.number() });

const deviceSchema = z.object({
  id: z.number(),
  name: z.string(),
  addresses: z.array(z.string()),
  created_at: z.number(),
  last_contact: z.number().nullable(),
  is_connected: z.boolean(),
  has_old_endpoint: z.boolean(),
});

const setupSchema = z.object({
  interface: z.string(),
  endpoint: endpointSchema,
  networks: z.array(z.string()),
  addresses: z.array(z.string()),
  state: z.enum(['turned_off', 'starting', 'up', 'down']),
  outside_change: z.string().nullable(),
  proxy: z.enum(['open', 'closed', 'refused', 'unknown']),
  is_ufw_enabled: z.boolean(),
  devices: z.array(deviceSchema),
});

const overviewSchema = z.object({
  is_software_installed: z.boolean(),
  server_address: z.string().nullable(),
  suggested_port: z.number(),
  unmanaged: z.array(z.object({ name: z.string(), is_up: z.boolean() })),
  setup: setupSchema.nullable(),
});

const publicAddressSchema = z.object({ address: z.string() });
const deviceConfigSchema = z.object({ config: z.string() });

export type Endpoint = z.infer<typeof endpointSchema>;
export type Device = z.infer<typeof deviceSchema>;
export type Setup = z.infer<typeof setupSchema>;
export type Overview = z.infer<typeof overviewSchema>;

export async function fetchOverview(options?: LoadOptions): Promise<Overview> {
  return getJson(overviewSchema, '/remote-access', options);
}

export async function setUp(endpoint: Endpoint): Promise<void> {
  await change('POST', '/remote-access/setup', endpoint);
}

export async function changeEndpoint(endpoint: Endpoint): Promise<void> {
  await change('PUT', '/remote-access/setup', endpoint);
}

export async function setEnabled(isEnabled: boolean): Promise<void> {
  await change('PUT', '/remote-access/enabled', { is_enabled: isEnabled });
}

export async function repair(): Promise<void> {
  await change('POST', '/remote-access/repair');
}

/** Makes the server ask an outside service, so call it only when the user chose to. */
export async function findPublicAddress(): Promise<string> {
  const { address } = await changeJson(publicAddressSchema, 'POST', '/remote-access/public-address');

  return address;
}

/** The answer holds the device's private key, which the server does not keep. */
export async function addDevice(name: string, usesServerDns: boolean): Promise<string> {
  const { config } = await changeJson(deviceConfigSchema, 'POST', '/remote-access/devices', {
    name,
    uses_server_dns: usesServerDns,
  });

  return config;
}

export async function revokeDevice(id: number): Promise<void> {
  await change('DELETE', `/remote-access/devices/${String(id)}`);
}
