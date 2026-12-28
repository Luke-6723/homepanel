import { z } from 'zod';

import { ApiError, change, changeJson, getJson } from '../../lib/api';
import type { LoadOptions } from '../../lib/api';

const rulesSchema = z.object({
  disk_health: z.boolean(),
  disk_space: z.boolean(),
  temperature: z.boolean(),
  failed_units: z.boolean(),
  stopped_containers: z.boolean(),
  security_updates: z.boolean(),
  new_address: z.boolean(),
});

const thresholdsSchema = z.object({
  disk_used_percent: z.number(),
  disk_celsius: z.number(),
  ssd_celsius: z.number(),
  processor_celsius: z.number(),
});

const channelSchema = z.enum(['discord_app', 'discord', 'email']);

const emailSettingsSchema = z.object({
  host: z.string(),
  port: z.number(),
  security: z.enum(['starttls', 'tls']),
  username: z.string(),
  sender: z.string(),
  recipients: z.array(z.string()),
});

const setupSchema = z.object({
  rules: rulesSchema,
  thresholds: thresholdsSchema,
  discord_app: z
    .object({
      application_id: z.string(),
      recipient: z.string().nullable(),
      failure: z.string().nullable(),
    })
    .nullable(),
  discord: z.object({ failure: z.string().nullable() }).nullable(),
  email: z
    .object({
      settings: emailSettingsSchema,
      has_password: z.boolean(),
      failure: z.string().nullable(),
    })
    .nullable(),
});

const signInSchema = z.object({ address: z.string() });

const testResultSchema = z.object({ error: z.string().nullable() });

const historySchema = z.object({
  alerts: z.array(
    z.object({
      id: z.number(),
      at: z.number(),
      event: z.enum(['started', 'ended', 'sign_in']),
      title: z.string(),
      detail: z.string(),
      deliveries: z.array(
        z.object({
          channel: channelSchema,
          status: z.enum(['waiting', 'sent', 'failed']),
          attempts: z.number(),
          next_attempt_at: z.number().nullable(),
          error: z.string().nullable(),
        }),
      ),
    }),
  ),
  has_more: z.boolean(),
});

export type Rules = z.infer<typeof rulesSchema>;
export type Thresholds = z.infer<typeof thresholdsSchema>;
export type Channel = z.infer<typeof channelSchema>;
export type EmailSettings = z.infer<typeof emailSettingsSchema>;
export type Setup = z.infer<typeof setupSchema>;
export type DiscordAppState = NonNullable<Setup['discord_app']>;
export type EmailState = NonNullable<Setup['email']>;
export type History = z.infer<typeof historySchema>;
export type Alert = History['alerts'][number];
export type Delivery = Alert['deliveries'][number];

export const channelNames: Record<Channel, string> = {
  discord_app: 'Discord message',
  discord: 'Discord webhook',
  email: 'Email',
};

export async function fetchSetup(options?: LoadOptions): Promise<Setup> {
  return getJson(setupSchema, '/alerts/setup', options);
}

export async function saveRules(rules: Rules, thresholds: Thresholds): Promise<void> {
  await change('PUT', '/alerts/rules', { rules, thresholds });
}

export async function saveDiscord(webhook: string): Promise<void> {
  await change('PUT', '/alerts/channels/discord', { webhook });
}

/** Without a secret or token the server keeps the saved one. */
export async function saveDiscordApp(
  applicationId: string,
  clientSecret: string,
  botToken: string,
): Promise<void> {
  await change('PUT', '/alerts/channels/discord_app', {
    application_id: applicationId,
    client_secret: clientSecret || null,
    bot_token: botToken || null,
  });
}

/** Returns the page of Discord where the user allows the app. */
export async function beginDiscordSignIn(): Promise<string> {
  const { address } = await changeJson(signInSchema, 'POST', '/alerts/channels/discord_app/sign-in');

  return address;
}

export async function finishDiscordSignIn(code: string, state: string): Promise<void> {
  await change('PUT', '/alerts/channels/discord_app/recipient', { code, state });
}

/** Without a password the server keeps the saved one. */
export async function saveEmail(settings: EmailSettings, password: string): Promise<void> {
  await change('PUT', '/alerts/channels/email', { ...settings, password: password || null });
}

export async function removeChannel(channel: Channel): Promise<void> {
  await change('DELETE', `/alerts/channels/${channel}`);
}

/** Fails with the error of Discord or the mail server if the test did not arrive. */
export async function sendTest(channel: Channel): Promise<void> {
  const { error } = await changeJson(testResultSchema, 'POST', `/alerts/channels/${channel}/test`);
  if (error !== null) {
    throw new ApiError('test_failed', 'The test did not arrive.', error);
  }
}

/** Loads the newest pages as one list, so that a refresh leaves no gap between them. */
export async function fetchHistory(pageCount: number, options: LoadOptions): Promise<History> {
  const history: History = { alerts: [], has_more: true };

  for (let page = 0; page < pageCount && history.has_more; page += 1) {
    let path = '/alerts/history';
    const last = history.alerts.at(-1);
    if (last !== undefined) {
      path += `?before=${String(last.id)}`;
    }
    const loaded = await getJson(historySchema, path, options);
    history.alerts.push(...loaded.alerts);
    history.has_more = loaded.has_more;
  }

  return history;
}
