import { useCallback, useRef, useState } from 'react';

import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';

interface Action {
  error: ApiError | null;
  isBusy: boolean;
  /** Does nothing while the last one is still running. */
  run: (work: () => Promise<void>) => void;
}

/** One change at a time, with its error. */
export function useAction(): Action {
  const [error, setError] = useState<ApiError | null>(null);
  const [isBusy, setIsBusy] = useState(false);
  const isRunning = useRef(false);

  const run = useCallback((work: () => Promise<void>) => {
    if (isRunning.current) {
      return;
    }
    isRunning.current = true;
    setIsBusy(true);
    setError(null);

    work()
      .catch((reason: unknown) => {
        setError(toApiError(reason));
      })
      .finally(() => {
        isRunning.current = false;
        setIsBusy(false);
      });
  }, []);

  return { error, isBusy, run };
}
