import { z } from 'zod';

import { change, changeJson, getJson } from '../../lib/api';
import type { LoadOptions } from '../../lib/api';

const containerSchema = z.object({
  id: z.string(),
  name: z.string(),
  image: z.string(),
  stack: z.string().nullable(),
  status: z.enum(['created', 'running', 'paused', 'restarting', 'removing', 'exited', 'dead']),
  is_unhealthy: z.boolean(),
  exit_code: z.number(),
  error: z.string(),
  started_at: z.string().nullable(),
  finished_at: z.string().nullable(),
  ports: z.array(z.string()),
});

const jobSummarySchema = z.object({
  id: z.number(),
  title: z.string(),
  stack: z.string().nullable(),
  status: z.enum(['running', 'succeeded', 'failed', 'interrupted']),
  started_at: z.number(),
});

export const jobSchema = jobSummarySchema.extend({ output: z.string() });

export const overviewSchema = z.object({
  engine: z.enum(['ready', 'stopped', 'missing']),
  has_compose: z.boolean(),
  stacks_folder: z.string(),
  containers: z.array(containerSchema),
  images: z.array(
    z.object({
      id: z.string(),
      tags: z.array(z.string()),
      size: z.number(),
      created_at: z.number(),
      used_by: z.array(z.string()),
    }),
  ),
  volumes: z.array(
    z.object({ name: z.string(), stack: z.string().nullable(), used_by: z.array(z.string()) }),
  ),
  networks: z.array(
    z.object({
      name: z.string(),
      driver: z.string(),
      subnets: z.array(z.string()),
      is_built_in: z.boolean(),
      used_by: z.array(z.string()),
    }),
  ),
  stacks: z.array(
    z.object({
      name: z.string(),
      path: z.string().nullable(),
      is_managed: z.boolean(),
      file_error: z.string().nullable(),
    }),
  ),
  jobs: z.array(jobSummarySchema),
});

const stackDetailSchema = z.object({
  name: z.string(),
  path: z.string(),
  text: z.string(),
  has_hidden_values: z.boolean(),
  variable_names: z.array(z.string()),
  volumes: z.array(z.string()),
});

const variableSchema = z.object({ name: z.string(), value: z.string() });

const stackFilesSchema = z.object({
  text: z.string(),
  variables_text: z.string().nullable(),
  variables: z.array(variableSchema),
});

const stackSavedSchema = z.object({ name: z.string() });

const logMessageSchema = z.discriminatedUnion('type', [
  z.object({ type: z.literal('lines'), value: z.array(z.string()) }),
  z.object({ type: z.literal('failed'), value: z.string() }),
]);

export type Overview = z.infer<typeof overviewSchema>;
export type Container = Overview['containers'][number];
export type Image = Overview['images'][number];
export type Volume = Overview['volumes'][number];
export type Network = Overview['networks'][number];
export type Stack = Overview['stacks'][number];
export type JobSummary = Overview['jobs'][number];
export type StackDetail = z.infer<typeof stackDetailSchema>;
export type StackFiles = z.infer<typeof stackFilesSchema>;
export type Variable = z.infer<typeof variableSchema>;
export type LogMessage = z.infer<typeof logMessageSchema>;
export type ContainerChange = 'start' | 'stop' | 'restart';
export type StackAction = 'start' | 'update' | 'stop';

export const overviewPath = '/docker/live';

export function jobPath(id: number): string {
  return `/docker/jobs/${String(id)}/live`;
}

export function logsPath(container: string): string {
  return `/docker/containers/${encodeURIComponent(container)}/logs`;
}

function stackPath(name: string, rest = ''): string {
  return `/docker/stacks/${encodeURIComponent(name)}${rest}`;
}

export function readLogMessage(data: unknown): LogMessage {
  return logMessageSchema.parse(JSON.parse(String(data)));
}

export async function changeContainer(name: string, wanted: ContainerChange): Promise<void> {
  await change('POST', `/docker/containers/${encodeURIComponent(name)}`, { change: wanted });
}

export async function removeContainer(name: string, typed: string): Promise<void> {
  await change('POST', `/docker/containers/${encodeURIComponent(name)}/remove`, { typed });
}

export async function removeImage(id: string): Promise<void> {
  await change('POST', `/docker/images/${encodeURIComponent(id)}/remove`);
}

export async function removeVolume(name: string, typed: string): Promise<void> {
  await change('POST', `/docker/volumes/${encodeURIComponent(name)}/remove`, { typed });
}

export async function removeNetwork(name: string): Promise<void> {
  await change('POST', `/docker/networks/${encodeURIComponent(name)}/remove`);
}

export async function fetchStack(name: string, options?: LoadOptions): Promise<StackDetail> {
  return getJson(stackDetailSchema, stackPath(name), options);
}

export async function fetchStackFiles(name: string): Promise<StackFiles> {
  return getJson(stackFilesSchema, stackPath(name, '/files'));
}

export async function createStack(
  name: string,
  text: string,
  variables: Variable[],
): Promise<string> {
  const body = { name, text, variables };
  const saved = await changeJson(stackSavedSchema, 'POST', '/docker/stacks', body);

  return saved.name;
}

export async function importStack(path: string): Promise<string> {
  const saved = await changeJson(stackSavedSchema, 'POST', '/docker/stacks/import', { path });

  return saved.name;
}

export async function saveCompose(name: string, original: string, text: string): Promise<void> {
  await change('PUT', stackPath(name, '/compose'), { original, text });
}

export async function saveVariables(
  name: string,
  original: string | null,
  variables: Variable[],
): Promise<void> {
  await change('PUT', stackPath(name, '/variables'), { original, variables });
}

export async function runStack(name: string, action: StackAction): Promise<void> {
  await change('POST', stackPath(name, '/run'), { action });
}

export async function removeStack(name: string, volumes: string[], typed: string): Promise<void> {
  await change('POST', stackPath(name, '/remove'), { volumes, typed });
}

export async function forgetStack(name: string): Promise<void> {
  await change('POST', stackPath(name, '/forget'));
}

export async function setStacksFolder(path: string): Promise<void> {
  await change('PUT', '/docker/stacks-folder', { path });
}
