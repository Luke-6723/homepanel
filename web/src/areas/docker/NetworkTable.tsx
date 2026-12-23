import { Network as NetworkIcon } from 'lucide-react';
import type { ReactNode } from 'react';

import { removeNetwork } from './api';
import type { Network } from './api';
import { usedBy } from './describe';
import { RowRemoval } from './RowRemoval';
import { Table, TableCell, TableHead, TableRow, TableRowHead } from '../../components/ui/table';
import { EmptyState } from '../../components/EmptyState';
import { Card } from '../../components/ui/card';

export function NetworkTable({ networks }: { networks: Network[] }): ReactNode {
  if (networks.length === 0) {
    return (
      <Card>
        <EmptyState Icon={NetworkIcon}>
          There are no networks.
        </EmptyState>
      </Card>
    );
  }

  return (
    <Card className="overflow-hidden">
      <Table>
        <thead>
          <tr>
            <TableHead>Network</TableHead>
            <TableHead>Used by</TableHead>
            <TableHead className="w-16">
              <span className="visually-hidden">Actions</span>
            </TableHead>
          </tr>
        </thead>
        <tbody>
          {networks.map((network) => (
            <TableRow key={network.name}>
              <TableRowHead>
                {network.name}
                <span className="block font-normal text-muted-foreground">
                  {[network.driver, ...network.subnets].join(', ')}
                </span>
              </TableRowHead>
              <TableCell>{usedBy(network.used_by)}</TableCell>
              <TableCell className="text-right">
                {network.is_built_in && <span className="text-sm text-muted-foreground">Part of Docker</span>}
                {!network.is_built_in && network.used_by.length === 0 && (
                  <RowRemoval
                    kind="network"
                    name={network.name}
                    onConfirm={() => removeNetwork(network.name)}
                  >
                    <p>No data is lost. A stack that needs it makes it again when it starts.</p>
                  </RowRemoval>
                )}
              </TableCell>
            </TableRow>
          ))}
        </tbody>
      </Table>
    </Card>
  );
}
