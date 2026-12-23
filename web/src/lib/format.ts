import type { AuditEntry } from './schemas';

const dateTime = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });

const settingNames: Record<string, string> = {
  session_idle_hours: 'the sign-out time',
  theme: 'the theme',
};

const succeeded: Record<AuditEntry['action'], (who: string, target: string) => string> = {
  sign_in: (who) => `${who} signed in`,
  sign_out: (who) => `${who} signed out`,
  end_session: (who, target) => `${who} ended a session of ${target}`,
  change_setting: (who, target) => `${who} changed ${settingNames[target] ?? target}`,
  change_file: (who, target) => `${who} changed ${target}`,
};

const failed: Record<AuditEntry['action'], (who: string, target: string) => string> = {
  sign_in: (who) => `Sign-in failed for ${who}`,
  sign_out: (who) => `Sign-out failed for ${who}`,
  end_session: (who, target) => `${who} could not end a session of ${target}`,
  change_setting: (who, target) => `${who} could not change ${settingNames[target] ?? target}`,
  change_file: (who, target) => `${who} could not change ${target}`,
};

const sentences = { succeeded, failed };

export function formatTime(unixSeconds: number): string {
  return dateTime.format(unixSeconds * 1000);
}

export function toIsoTime(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toISOString();
}

export function describeEntry(entry: AuditEntry): string {
  const who = entry.username ?? 'an unknown user';

  return sentences[entry.result][entry.action](who, entry.target);
}

/** `count` with the right form of the noun, for example "1 session" or "2 sessions". */
export function countOf(count: number, singular: string, plural: string): string {
  if (count === 1) {
    return `1 ${singular}`;
  }

  return `${String(count)} ${plural}`;
}
