import { useCallback, useEffect, useRef, useState } from 'react';

import { toApiError } from './api';
import type { ApiError, LoadOptions } from './api';

const RETRY_DELAY_MS = 5000;

export interface Resource<T> {
  data: T | null;
  error: ApiError | null;
  reload: () => void;
}

export function isLoading({ data, error }: Resource<unknown>): boolean {
  return data === null && error === null;
}

/**
 * Loads data when the component appears, and again every `refreshMs` if given. `load`
 * must be a stable function. The last data stays available after an error, and a lost
 * connection is retried by itself.
 */
export function useResource<T>(
  load: (options: LoadOptions) => Promise<T>,
  refreshMs?: number,
): Resource<T> {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [attempt, setAttempt] = useState(0);
  const isBackground = useRef(false);
  const start = useCallback((byPage: boolean) => {
    isBackground.current = byPage;
    setAttempt((current) => current + 1);
  }, []);
  const reload = useCallback(() => {
    start(false);
  }, [start]);

  useEffect(() => {
    let isCurrent = true;
    load({ isBackground: isBackground.current }).then(
      (loaded) => {
        if (isCurrent) {
          setData(loaded);
          setError(null);
        }
      },
      (reason: unknown) => {
        if (isCurrent) {
          setError(toApiError(reason));
        }
      },
    );

    return () => {
      isCurrent = false;
    };
  }, [load, attempt]);

  useEffect(() => {
    let delay = refreshMs;
    if (error?.isDisconnected === true) {
      delay = RETRY_DELAY_MS;
    }
    if (delay === undefined) {
      return undefined;
    }
    const timer = setInterval(() => {
      start(true);
    }, delay);

    return () => {
      clearInterval(timer);
    };
  }, [error, refreshMs, start]);

  return { data, error, reload };
}
