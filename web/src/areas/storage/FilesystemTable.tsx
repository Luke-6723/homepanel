import type { ReactNode } from 'react';

import type { Filesystem } from './api';
import { SpaceUse } from './SpaceUse';

function placeOf(filesystem: Filesystem): string {
  if (filesystem.disk === null) {
    return `${filesystem.kind} on several disks`;
  }

  return `${filesystem.kind} on ${filesystem.disk}`;
}

export function FilesystemTable({ filesystems }: { filesystems: Filesystem[] }): ReactNode {
  return (
    <section className="storage-column" aria-labelledby="filesystems">
      <h2 id="filesystems">Filesystems</h2>
      {filesystems.length === 0 && <p>No disk is mounted.</p>}
      {filesystems.length > 0 && (
        <table>
          <caption className="visually-hidden">Mounted filesystems and how full they are</caption>
          <thead>
            <tr>
              <th scope="col">Mounted at</th>
              <th scope="col">Use</th>
            </tr>
          </thead>
          <tbody>
            {filesystems.map((filesystem) => (
              <tr key={filesystem.mount_point}>
                <th scope="row">
                  {filesystem.mount_point}
                  <span className="secondary line">{placeOf(filesystem)}</span>
                </th>
                <td>
                  <SpaceUse space={filesystem.space} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}
