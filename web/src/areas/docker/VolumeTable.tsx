import type { ReactNode } from 'react';

import { removeVolume } from './api';
import type { Volume } from './api';
import { usedBy } from './describe';
import { RemoveButton } from './RemoveButton';

export function VolumeTable({ volumes }: { volumes: Volume[] }): ReactNode {
  if (volumes.length === 0) {
    return <p>There are no volumes. They appear when a stack that uses one starts.</p>;
  }

  return (
    <table className="docker-table">
      <thead>
        <tr>
          <th scope="col">Volume</th>
          <th scope="col">Used by</th>
          <th scope="col">Action</th>
        </tr>
      </thead>
      <tbody>
        {volumes.map(({ name, stack, used_by: users }) => (
          <tr key={name}>
            <th scope="row">
              {name}
              {stack !== null && <span className="secondary line">Stack {stack}</span>}
            </th>
            <td>{usedBy(users)}</td>
            <td>
              {users.length === 0 && (
                <RemoveButton
                  kind="volume"
                  name={name}
                  needsTyping
                  onConfirm={(typed) => removeVolume(name, typed)}
                >
                  <p>
                    Everything stored in the volume <strong>{name}</strong> will be lost. This
                    cannot be undone.
                  </p>
                </RemoveButton>
              )}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
