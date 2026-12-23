import type { OtherSetting } from './api';

export function formatOther(settings: OtherSetting[]): string {
  return settings.map(({ name, value }) => `${name} = ${value}`).join('\n');
}

/** One setting for each line, written like in smb.conf. Returns the first bad line instead. */
export function parseOther(text: string): OtherSetting[] | { badLine: string } {
  const settings: OtherSetting[] = [];
  for (const line of text.split('\n')) {
    if (line.trim() === '') {
      continue;
    }
    const position = line.indexOf('=');
    const name = line.slice(0, position).trim();
    if (position === -1 || name === '') {
      return { badLine: line.trim() };
    }
    settings.push({ name, value: line.slice(position + 1).trim() });
  }

  return settings;
}
