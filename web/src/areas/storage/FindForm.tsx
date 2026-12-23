import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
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
export function FindForm({ pool }: { pool: Pool }): ReactNode {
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
    <form className="panel" onSubmit={find}>
      <h3 className="storage-heading">Find a file</h3>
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
      <p className="secondary">Shows which disk holds it. This can wake disks that are asleep.</p>
      {action.error !== null && <ErrorNotice error={action.error} />}
      <button type="submit" className="fit" aria-disabled={action.isBusy}>
        Find
      </button>
      <div role="status">
        {locations.length > 0 && (
          <ul className="storage-list">
            {locations.map((location) => (
              <li key={location.path}>
                <strong>{location.path}</strong> {describeLocation(location)}
              </li>
            ))}
          </ul>
        )}
      </div>
    </form>
  );
}
