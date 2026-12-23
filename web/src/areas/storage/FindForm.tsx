import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Button } from '../../components/ui/button';
import { Dialog, DialogFooter, DialogPanel } from '../../components/ui/dialog';
import { formatBytes } from '../../lib/format';
import { locate } from './api';
import type { Location, Pool } from './api';
import { useAction } from './useAction';

function describeLocation(location: Location): string {
  if (location.is_folder) {
    return 'Folder';
  }

  return formatBytes(location.size);
}

/** Finds the member disk that holds a file. */
export function FindDialog({ pool, onClose }: { pool: Pool; onClose: () => void }): ReactNode {
  const [path, setPath] = useState('');
  const [locations, setLocations] = useState<Location[]>([]);
  const action = useAction(() => undefined);

  const find = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    setLocations([]);
    action.run(async () => {
      setLocations(await locate(pool.mount_point, path));
    });
  };

  return (
    <Dialog title="Find a file" onClose={onClose}>
      <form className="flex min-h-0 flex-col" onSubmit={find}>
        <DialogPanel>
          <label>
            File or folder in {pool.mount_point}
            <input
              autoComplete="off"
              autoCapitalize="none"
              spellCheck={false}
              required
              value={path}
              onChange={(event) => {
                setPath(event.target.value);
              }}
            />
          </label>
          <p className="text-sm text-muted-foreground">Shows which disk holds it. This can wake disks that are asleep.</p>
          {action.error !== null && <ErrorNotice error={action.error} />}
          <div role="status">
            {locations.length > 0 && (
              <ul className="flex flex-col gap-1 text-sm wrap-anywhere">
                {locations.map((location) => (
                  <li key={location.path}>
                    <strong>{location.path}</strong> {describeLocation(location)}
                  </li>
                ))}
              </ul>
            )}
          </div>
        </DialogPanel>
        <DialogFooter>
          <Button type="submit" variant="default" aria-disabled={action.isBusy}>
            Find
          </Button>
        </DialogFooter>
      </form>
    </Dialog>
  );
}
