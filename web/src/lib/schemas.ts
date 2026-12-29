import { z } from 'zod';

// Without this zod compiles its checks with eval, which the content security policy blocks.
z.config({ jitless: true });

export const themeSchema = z.enum(['dark', 'light', 'system']);

export const sessionSchema = z.object({
  username: z.string(),
  server_name: z.string(),
  has_graphics_card: z.boolean(),
  has_lights: z.boolean(),
  has_runners: z.boolean(),
  version: z.string(),
  theme: themeSchema,
});

export const activeSessionsSchema = z.array(
  z.object({
    id: z.number(),
    username: z.string(),
    client_address: z.string(),
    created_at: z.number(),
    last_used_at: z.number(),
    is_current: z.boolean(),
  }),
);

export const settingsSchema = z.object({
  session_idle_hours: z.number(),
  theme: themeSchema,
});

export const auditPageSchema = z.object({
  entries: z.array(
    z.object({
      id: z.number(),
      at: z.number(),
      username: z.string().nullable(),
      client_address: z.string(),
      action: z.enum(['sign_in', 'sign_out', 'end_session', 'change_setting', 'change_file', 'perform']),
      target: z.string(),
      result: z.enum(['succeeded', 'failed']),
      detail: z.string(),
    }),
  ),
  has_more: z.boolean(),
  failures_last_day: z.number(),
});

export const problemsSchema = z.array(
  z.object({
    kind: z.enum([
      'disk_health',
      'disk_space',
      'temperature',
      'failed_unit',
      'stopped_container',
      'security_updates',
      'reboot_needed',
      'no_redundancy',
      'storage_missing',
      'no_alert_channel',
      'alert_delivery',
      'remote_access',
    ]),
    subject: z.string(),
    severity: z.enum(['failed', 'warning']),
    title: z.string(),
    detail: z.string(),
  }),
);

export const errorSchema = z.object({
  code: z.string(),
  message: z.string(),
  detail: z.string().nullable(),
});

export type Theme = z.infer<typeof themeSchema>;
export type Session = z.infer<typeof sessionSchema>;
export type ActiveSession = z.infer<typeof activeSessionsSchema>[number];
export type Settings = z.infer<typeof settingsSchema>;
export type AuditPage = z.infer<typeof auditPageSchema>;
export type Problem = z.infer<typeof problemsSchema>[number];
export type AuditEntry = AuditPage['entries'][number];
