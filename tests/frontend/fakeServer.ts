import { vi } from 'vitest';

type Handler = (body: unknown) => Response | Promise<Response>;

export const session = {
  username: 'alice',
  server_name: 'example',
  has_graphics_card: true,
  has_lights: true,
  has_runners: true,
  version: '0.1.0',
  theme: 'dark',
};

export const emptyAudit = { entries: [], has_more: false, failures_last_day: 0 };

export function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), { status });
}

export function refusal(status: number, code: string, message: string): Response {
  return json({ code, message, detail: null }, status);
}

/** Answers `fetch` from a table of "METHOD /path" keys and returns the calls it got. */
export function fakeServer(handlers: Record<string, Handler>): string[] {
  const calls: string[] = [];

  vi.stubGlobal('fetch', async (path: string, options: RequestInit) => {
    const call = `${options.method ?? 'GET'} ${path}`;
    calls.push(call);
    const handler = handlers[call];
    if (handler === undefined) {
      throw new Error(`No answer is set up for ${call}.`);
    }

    let body: unknown = null;
    if (typeof options.body === 'string') {
      body = JSON.parse(options.body);
    }
    return handler(body);
  });

  return calls;
}
