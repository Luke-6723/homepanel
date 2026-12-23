import { useState } from 'react';

import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';

export interface Action {
  error: ApiError | null;
  isBusy: boolean;
  /** Does nothing while the last call is still under way. */
  run: (call: () => Promise<void>) => void;
}

/** One change at a time, with its error. */
export function useAction(onDone: () => void): Action {
  const [error, setError] = useState<ApiError | null>(null);
  const [isBusy, setIsBusy] = useState(false);

  const run = (call: () => Promise<void>): void => {
    if (isBusy) {
      return;
    }
    setIsBusy(true);
    setError(null);

    call()
      .then(onDone, (reason: unknown) => {
        setError(toApiError(reason));
      })
      .finally(() => {
        setIsBusy(false);
      });
  };

  return { error, isBusy, run };
}
