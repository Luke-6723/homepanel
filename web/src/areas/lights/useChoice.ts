import { useRef, useState } from 'react';

import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';
import { changeLights } from './api';
import type { Choice } from './api';

/** Long enough that moving a slider does not send every step. */
const PAUSE_MS = 250;

export interface ChoiceState {
  /** Null until the user chooses something on this page. */
  choice: Choice | null;
  error: ApiError | null;
  change: (choice: Choice) => void;
  /** For a control that sends many values in a row. */
  changeSoon: (choice: Choice) => void;
}

/** Shows a choice at once and saves it. */
export function useChoice(): ChoiceState {
  const [choice, setChoice] = useState<Choice | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const saved = useRef<Choice | null>(null);
  const wanted = useRef<Choice | null>(null);
  const isSaving = useRef(false);
  const pause = useRef<ReturnType<typeof setTimeout>>(undefined);

  const show = (shown: Choice | null): void => {
    wanted.current = shown;
    setChoice(shown);
  };

  // One request at a time, so that quick choices cannot arrive out of order.
  const saveLatest = async (): Promise<void> => {
    if (isSaving.current) {
      return;
    }
    isSaving.current = true;

    while (wanted.current !== null && wanted.current !== saved.current) {
      const chosen = wanted.current;
      try {
        await changeLights(chosen);
        saved.current = chosen;
      } catch (reason) {
        if (wanted.current === chosen) {
          show(saved.current);
          setError(toApiError(reason));
        }
      }
    }
    isSaving.current = false;
  };

  const changeAfter = (chosen: Choice, delay: number): void => {
    clearTimeout(pause.current);
    setError(null);
    show(chosen);
    pause.current = setTimeout(() => {
      void saveLatest();
    }, delay);
  };

  return {
    choice,
    error,
    change: (chosen) => {
      changeAfter(chosen, 0);
    },
    changeSoon: (chosen) => {
      changeAfter(chosen, PAUSE_MS);
    },
  };
}
