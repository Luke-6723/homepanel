import { useCallback, useEffect, useState } from 'react';

import { toApiError } from './api';
import type { ApiError } from './api';

const RETRY_DELAY_MS = 5000;

export interface Resource<T> {
  data: T | null;
  error: ApiError | null;
  reload: () => void;
}

/**
 * Loads data when the component appears. `load` must be a stable function. The last
 * data stays available after an error, and a lost connection is retried by itself.
 */
export function useResource<T>(load: () => Promise<T>): Resource<T> {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [attempt, setAttempt] = useState(0);
  const reload = useCallback(() => {
    setAttempt((current) => current + 1);
  }, []);

  useEffect(() => {
    let isCurrent = true;
    load().then(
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
    if (error?.isDisconnected !== true) {
      return undefined;
    }
    const timer = setTimeout(reload, RETRY_DELAY_MS);

    return () => {
      clearTimeout(timer);
    };
  }, [error, reload]);

  return { data, error, reload };
}
