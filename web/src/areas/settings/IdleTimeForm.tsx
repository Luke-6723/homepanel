import { useState } from 'react';
import type { ReactNode } from 'react';

import { FormCard } from '../../components/FormCard';
import { changeSettings, toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';

export function IdleTimeForm({ savedHours }: { savedHours: number }): ReactNode {
  const [hours, setHours] = useState(String(savedHours));
  const [error, setError] = useState<ApiError | null>(null);
  const [isSaved, setIsSaved] = useState(false);

  const save = (): void => {
    setError(null);
    setIsSaved(false);

    changeSettings({ session_idle_hours: Number(hours) }).then(
      () => {
        setIsSaved(true);
      },
      (reason: unknown) => {
        setError(toApiError(reason));
      },
    );
  };

  return (
    <FormCard
      title="Sign out when idle"
      action="Save"
      error={error}
      status={isSaved && 'Saved'}
      onSubmit={save}
    >
      <label>
        Hours without use
        <input
          name="hours"
          type="number"
          inputMode="numeric"
          min={1}
          max={720}
          step={1}
          required
          aria-describedby="hours-help"
          value={hours}
          onChange={(event) => {
            setHours(event.target.value);
            setIsSaved(false);
          }}
        />
      </label>
      <p id="hours-help" className="text-sm text-muted-foreground">
        From 1 to 720. This also applies to sessions that are already open.
      </p>
    </FormCard>
  );
}
