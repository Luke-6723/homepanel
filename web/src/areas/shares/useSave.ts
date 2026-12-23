import { useState } from 'react';

import { ApiError, toApiError } from '../../lib/api';

interface Save {
  error: ApiError | null;
  isSaving: boolean;
  run: (work: () => Promise<void>) => void;
  refuse: (message: string) => void;
}

/** The busy and error state of a form. `onSaved` runs after a change that worked. */
export function useSave(onSaved: () => void): Save {
  const [error, setError] = useState<ApiError | null>(null);
  const [isSaving, setIsSaving] = useState(false);

  const run = (work: () => Promise<void>): void => {
    if (isSaving) {
      return;
    }
    setIsSaving(true);
    setError(null);

    work().then(onSaved, (reason: unknown) => {
      setError(toApiError(reason));
      setIsSaving(false);
    });
  };
  const refuse = (message: string): void => {
    setError(new ApiError('invalid_input', message));
  };

  return { error, isSaving, run, refuse };
}
