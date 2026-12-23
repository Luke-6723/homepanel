import { z } from 'zod';

import { change, changeJson } from '../../lib/api';
import { streamUrl } from '../../lib/useLive';

export interface Size {
  columns: number;
  rows: number;
}

const openedSchema = z.object({ id: z.string() });

export const eventSchema = z.discriminatedUnion('type', [
  z.object({ type: z.literal('attached'), replay_bytes: z.number() }),
  z.object({ type: z.literal('ended') }),
  z.object({ type: z.literal('taken') }),
  z.object({ type: z.literal('gone') }),
]);

export type TerminalEvent = z.infer<typeof eventSchema>;

export type Control =
  | { type: 'resize'; columns: number; rows: number }
  | { type: 'received'; bytes: number }
  | { type: 'used' };

export async function openTerminal(size: Size): Promise<string> {
  const { id } = await changeJson(openedSchema, 'POST', '/terminal', size);
  return id;
}

export async function closeTerminal(id: string): Promise<void> {
  await change('DELETE', `/terminal/${id}`);
}

export function terminalUrl(id: string, { columns, rows }: Size): string {
  return streamUrl(`/terminal/${id}/live?columns=${String(columns)}&rows=${String(rows)}`);
}
