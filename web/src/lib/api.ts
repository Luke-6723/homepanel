import type { z } from 'zod';

import {
  activeSessionsSchema,
  auditPageSchema,
  errorSchema,
  sessionSchema,
  settingsSchema,
} from './schemas';
import type { ActiveSession, AuditPage, Session, Settings } from './schemas';

const DISCONNECTED = 'disconnected';
const UNREADABLE = 'unreadable';
const SESSION_REQUIRED = 'session_required';
const GATEWAY_STATUSES = [502, 503, 504];

export class ApiError extends Error {
  readonly code: string;
  readonly detail: string | null;

  constructor(code: string, message: string, detail: string | null = null) {
    super(message);
    this.name = 'ApiError';
    this.code = code;
    this.detail = detail;
  }

  get isDisconnected(): boolean {
    return this.code === DISCONNECTED;
  }

  get isSessionOver(): boolean {
    return this.code === SESSION_REQUIRED;
  }
}

/**
 * Fires `sessionover` when the server says that the browser is no longer signed in, and
 * `signedout` when the user chose to leave.
 */
export const sessionEvents = new EventTarget();

export function toApiError(error: unknown): ApiError {
  if (error instanceof ApiError) {
    return error;
  }

  return new ApiError(UNREADABLE, 'The panel ran into an unexpected problem.');
}

async function send(path: string, options: RequestInit): Promise<Response> {
  let response: Response;
  try {
    response = await fetch(`/api${path}`, options);
  } catch {
    throw new ApiError(DISCONNECTED, 'The server cannot be reached.');
  }
  if (response.ok) {
    return response;
  }

  const error = await readError(response);
  if (error.isSessionOver) {
    sessionEvents.dispatchEvent(new Event('sessionover'));
  }
  throw error;
}

async function readError(response: Response): Promise<ApiError> {
  if (GATEWAY_STATUSES.includes(response.status)) {
    return new ApiError(DISCONNECTED, 'homepanel is not answering on the server.');
  }

  const body: unknown = await response.json().catch(() => null);
  const error = errorSchema.safeParse(body);
  if (!error.success) {
    return new ApiError(UNREADABLE, `The server refused the request (${String(response.status)}).`);
  }

  return new ApiError(error.data.code, error.data.message, error.data.detail);
}

async function read<T>(schema: z.ZodType<T>, response: Response): Promise<T> {
  return parse(schema, await response.json().catch(() => null));
}

export function parse<T>(schema: z.ZodType<T>, body: unknown): T {
  const result = schema.safeParse(body);
  if (!result.success) {
    throw new ApiError(UNREADABLE, 'The server sent an answer this page cannot read. Reload it.');
  }

  return result.data;
}

function withBody(method: ChangeMethod, body: unknown): RequestInit {
  if (body === undefined) {
    return { method };
  }

  return {
    method,
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  };
}

export type ChangeMethod = 'POST' | 'PUT' | 'PATCH' | 'DELETE';

/** What `useResource` passes to every load function. */
export interface LoadOptions {
  /** The page asked by itself, so this must not keep the session alive. */
  isBackground?: boolean;
}

export async function getJson<T>(
  schema: z.ZodType<T>,
  path: string,
  { isBackground = false }: LoadOptions = {},
): Promise<T> {
  const options: RequestInit = {};
  if (isBackground) {
    options.headers = { 'X-Homepanel-Background': '1' };
  }

  return read(schema, await send(path, options));
}

/** Asks for a change whose answer has a body. */
export async function changeJson<T>(
  schema: z.ZodType<T>,
  method: ChangeMethod,
  path: string,
  body?: unknown,
): Promise<T> {
  return read(schema, await send(path, withBody(method, body)));
}

/** Asks for a change whose answer has no body. */
export async function change(method: ChangeMethod, path: string, body?: unknown): Promise<void> {
  await send(path, withBody(method, body));
}

export async function fetchSession(options?: LoadOptions): Promise<Session> {
  return getJson(sessionSchema, '/session', options);
}

export async function signIn(username: string, password: string): Promise<Session> {
  return changeJson(sessionSchema, 'POST', '/sign-in', { username, password });
}

export async function signOut(): Promise<void> {
  await change('POST', '/sign-out');
  sessionEvents.dispatchEvent(new Event('signedout'));
}

export async function fetchActiveSessions(options?: LoadOptions): Promise<ActiveSession[]> {
  return getJson(activeSessionsSchema, '/sessions', options);
}

export async function endSession(id: number): Promise<void> {
  await change('DELETE', `/sessions/${String(id)}`);
}

export async function fetchSettings(options?: LoadOptions): Promise<Settings> {
  return getJson(settingsSchema, '/settings', options);
}

export async function changeSettings(settings: Partial<Settings>): Promise<Settings> {
  return changeJson(settingsSchema, 'PATCH', '/settings', settings);
}

export async function fetchAudit(before?: number, options?: LoadOptions): Promise<AuditPage> {
  let path = '/audit';
  if (before !== undefined) {
    path += `?before=${String(before)}`;
  }

  return getJson(auditPageSchema, path, options);
}
