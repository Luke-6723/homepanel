import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { changePool } from './api';
import type { Pool, PoolChange } from './api';
import { BYTES_PER_GIB, policyChoices } from './describe';
import { useAction } from './useAction';

function toGib(bytes: number): string {
  return String(Number((bytes / BYTES_PER_GIB).toFixed(2)));
}

export function PoolSettings({
  pool,
  onChanged,
}: {
  pool: Pool;
  onChanged: () => void;
}): ReactNode {
  const [policy, setPolicy] = useState(pool.create_policy);
  const [minimumFree, setMinimumFree] = useState(toGib(pool.minimum_free_bytes));
  const [isSaved, setIsSaved] = useState(false);
  const action = useAction(() => {
    setIsSaved(true);
    onChanged();
  });

  const save = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    const settings: PoolChange = {};
    if (policy !== pool.create_policy) {
      settings.create_policy = policy;
    }
    if (minimumFree !== toGib(pool.minimum_free_bytes)) {
      settings.minimum_free_bytes = Math.round(Number(minimumFree) * 1024) * 2 ** 20;
    }
    if (Object.keys(settings).length === 0) {
      setIsSaved(true);
      return;
    }

    setIsSaved(false);
    action.run(() => changePool(pool.mount_point, settings));
  };

  return (
    <form className="panel" onSubmit={save}>
      <h3 className="storage-heading">New files</h3>
      <label>
        Save them on
        <select
          value={policy}
          onChange={(event) => {
            setPolicy(event.target.value);
            setIsSaved(false);
          }}
        >
          {policyChoices(pool.create_policy).map(([value, name]) => (
            <option key={value} value={value}>
              {name}
            </option>
          ))}
        </select>
      </label>
      <label>
        Minimum free space, in GiB
        <input
          type="number"
          inputMode="decimal"
          min={0}
          step={0.01}
          required
          aria-describedby="minimum-help"
          value={minimumFree}
          onChange={(event) => {
            setMinimumFree(event.target.value);
            setIsSaved(false);
          }}
        />
      </label>
      <p id="minimum-help" className="secondary">
        A disk with less free space than this gets no new files.
      </p>
      {action.error !== null && <ErrorNotice error={action.error} />}
      <div className="row">
        <button type="submit" className="primary" aria-disabled={action.isBusy}>
          Save
        </button>
        <span role="status">{isSaved && 'Saved'}</span>
      </div>
    </form>
  );
}
