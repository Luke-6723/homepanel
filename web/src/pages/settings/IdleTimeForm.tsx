import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { changeSettings, toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';

export function IdleTimeForm({ savedHours }: { savedHours: number }): ReactNode {
  const [hours, setHours] = useState(String(savedHours));
  const [error, setError] = useState<ApiError | null>(null);
  const [isSaved, setIsSaved] = useState(false);

  const save = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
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
    <form className="panel" onSubmit={save}>
      <h2>Sign out when idle</h2>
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
      <p id="hours-help" className="secondary">
        From 1 to 720. This also applies to sessions that are already open.
      </p>
      {error !== null && <ErrorNotice error={error} />}
      <div className="row">
        <button type="submit" className="primary">
          Save
        </button>
        <span role="status">{isSaved && 'Saved'}</span>
      </div>
    </form>
  );
}
