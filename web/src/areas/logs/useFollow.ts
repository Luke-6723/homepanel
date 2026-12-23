import { useEffect, useRef, useState } from 'react';

import { ApiError, fetchSession, parse, toApiError } from '../../lib/api';
import { streamUrl } from '../../lib/useLive';
import { logEntriesSchema, logPath } from './api';
import type { LogEntry } from './api';

const RETRY_DELAY_MS = 5000;
/** A page with more rows than this becomes slow. */
const MAX_NEW_ENTRIES = 1000;

interface Followed {
  /** Newest first. */
  entries: LogEntry[];
  error: ApiError | null;
}

/**
 * Collects entries written after `newest`, or from now on. After a lost connection
 * or a pause it continues where it stopped. `query` must stay the same between renders.
 */
export function useFollow(query: URLSearchParams, newest: string | undefined, isOn: boolean): Followed {
  const [entries, setEntries] = useState<LogEntry[]>([]);
  const [error, setError] = useState<ApiError | null>(null);
  const last = useRef(newest);

  useEffect(() => {
    if (!isOn) {
      return undefined;
    }
    let socket: WebSocket;
    let retry: ReturnType<typeof setTimeout> | undefined;

    const connect = (): void => {
      socket = new WebSocket(streamUrl(logPath('/logs/live', query, last.current)));
      socket.onopen = () => {
        setError(null);
      };
      socket.onmessage = (event: MessageEvent<unknown>) => {
        try {
          const added = parse(logEntriesSchema, JSON.parse(String(event.data))).reverse();
          last.current = added[0]?.cursor ?? last.current;
          setEntries((current) => [...added, ...current].slice(0, MAX_NEW_ENTRIES));
        } catch (reason) {
          setError(toApiError(reason));
        }
      };
      socket.onclose = () => {
        setError(new ApiError('disconnected', 'New entries are not arriving.'));
        // A WebSocket does not say why it was refused. This finds out if the session ended.
        fetchSession({ isBackground: true }).catch(() => undefined);
        retry = setTimeout(connect, RETRY_DELAY_MS);
      };
    };
    connect();

    return () => {
      socket.onclose = null;
      socket.close();
      clearTimeout(retry);
      setError(null);
    };
  }, [query, isOn]);

  return { entries, error };
}
