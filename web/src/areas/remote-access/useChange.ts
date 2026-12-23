import { useState } from 'react';

import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';

interface Change {
  isBusy: boolean;
  error: ApiError | null;
  /** Ignored while an earlier change is still running. */
  run: (work: () => Promise<void>) => void;
}

export function useChange(): Change {
  const [isBusy, setIsBusy] = useState(false);
  const [error, setError] = useState<ApiError | null>(null);

  const run = (work: () => Promise<void>): void => {
    if (isBusy) {
      return;
    }
    setIsBusy(true);
    setError(null);

    work()
      .catch((reason: unknown) => {
        setError(toApiError(reason));
      })
      .finally(() => {
        setIsBusy(false);
      });
  };

  return { isBusy, error, run };
}
