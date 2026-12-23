import type { ReactNode } from 'react';

import { removeNetwork } from './api';
import type { Network } from './api';
import { usedBy } from './describe';
import { RemoveButton } from './RemoveButton';

export function NetworkTable({ networks }: { networks: Network[] }): ReactNode {
  if (networks.length === 0) {
    return <p>There are no networks.</p>;
  }

  return (
    <table className="docker-table">
      <thead>
        <tr>
          <th scope="col">Network</th>
          <th scope="col">Used by</th>
          <th scope="col">Action</th>
        </tr>
      </thead>
      <tbody>
        {networks.map((network) => (
          <tr key={network.name}>
            <th scope="row">
              {network.name}
              <span className="secondary line">
                {[network.driver, ...network.subnets].join(', ')}
              </span>
            </th>
            <td>{usedBy(network.used_by)}</td>
            <td>
              {network.is_built_in && <span className="secondary">Part of Docker</span>}
              {!network.is_built_in && network.used_by.length === 0 && (
                <RemoveButton
                  kind="network"
                  name={network.name}
                  onConfirm={() => removeNetwork(network.name)}
                >
                  <p>No data is lost. A stack that needs it makes it again when it starts.</p>
                </RemoveButton>
              )}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
