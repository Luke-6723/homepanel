import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Button } from '../../components/ui/button';
import { Dialog, DialogFooter, DialogPanel } from '../../components/ui/dialog';
import { changePool } from './api';
import type { Pool, PoolChange } from './api';
import { BYTES_PER_GIB, policyChoices } from './describe';
import { useAction } from './useAction';

function toGib(bytes: number): string {
  return String(Number((bytes / BYTES_PER_GIB).toFixed(2)));
}

interface PoolSettingsProps {
  pool: Pool;
  onChanged: () => void;
  onClose: () => void;
}

export function PoolSettings({ pool, onChanged, onClose }: PoolSettingsProps): ReactNode {
  const [policy, setPolicy] = useState(pool.create_policy);
  const [minimumFree, setMinimumFree] = useState(toGib(pool.minimum_free_bytes));
  const action = useAction(() => {
    onChanged();
    onClose();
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
      onClose();
      return;
    }

    action.run(() => changePool(pool.mount_point, settings));
  };

  return (
    <Dialog title="Pool settings" onClose={onClose}>
      <form className="flex min-h-0 flex-col" onSubmit={save}>
        <DialogPanel>
          <label>
            Save new files on
            <select
              value={policy}
              onChange={(event) => {
                setPolicy(event.target.value);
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
              }}
            />
          </label>
          <p id="minimum-help" className="text-sm text-muted-foreground">
            A disk with less free space than this gets no new files.
          </p>
          {action.error !== null && <ErrorNotice error={action.error} />}
        </DialogPanel>
        <DialogFooter>
          <Button type="submit" variant="default" aria-disabled={action.isBusy}>
            Save
          </Button>
        </DialogFooter>
      </form>
    </Dialog>
  );
}
