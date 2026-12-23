import { useState } from 'react';

import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';

export interface Action {
  error: ApiError | null;
  /** What to say after it worked. */
  message: string;
  isBusy: boolean;
  run: (work: () => Promise<void>, message: string) => void;
  clear: () => void;
}

/** The state of the buttons in one panel, of which one works at a time. */
export function useAction(onDone: () => void): Action {
  const [error, setError] = useState<ApiError | null>(null);
  const [message, setMessage] = useState('');
  const [isBusy, setIsBusy] = useState(false);

  const clear = (): void => {
    setError(null);
    setMessage('');
  };

  const run = (work: () => Promise<void>, doneMessage: string): void => {
    if (isBusy) {
      return;
    }
    clear();
    setIsBusy(true);

    work()
      .then(
        () => {
          setMessage(doneMessage);
        },
        (reason: unknown) => {
          setError(toApiError(reason));
        },
      )
      .finally(() => {
        setIsBusy(false);
        onDone();
      });
  };

  return { error, message, isBusy, run, clear };
}
