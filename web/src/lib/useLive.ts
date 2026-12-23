import { useCallback, useEffect, useState } from 'react';
import type { z } from 'zod';

import { ApiError, fetchSession, parse, toApiError } from './api';
import type { Resource } from './useResource';

const RETRY_DELAY_MS = 5000;

export function streamUrl(path: string): string {
  return `${window.location.origin.replace(/^http/, 'ws')}/api${path}`;
}

/**
 * Follows a stream that sends the full state as JSON, and connects again by itself.
 * `schema` must be a constant. For anything else than full states, such as a terminal,
 * use a WebSocket on `streamUrl(path)` directly.
 */
export function useLive<T>(schema: z.ZodType<T>, path: string): Resource<T> {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [attempt, setAttempt] = useState(0);
  const reload = useCallback(() => {
    setAttempt((current) => current + 1);
  }, []);

  useEffect(() => {
    const socket = new WebSocket(streamUrl(path));
    let retry: ReturnType<typeof setTimeout> | undefined;

    socket.onmessage = (event: MessageEvent<unknown>) => {
      try {
        setData(parse(schema, JSON.parse(String(event.data))));
        setError(null);
      } catch (reason) {
        setError(toApiError(reason));
      }
    };
    socket.onclose = () => {
      setError(new ApiError('disconnected', 'The live connection was lost.'));
      // A WebSocket does not say why it was refused. This finds out if the session ended.
      fetchSession({ isBackground: true }).catch(() => undefined);
      retry = setTimeout(reload, RETRY_DELAY_MS);
    };

    return () => {
      socket.onclose = null;
      socket.close();
      clearTimeout(retry);
    };
  }, [schema, path, attempt, reload]);

  return { data, error, reload };
}
