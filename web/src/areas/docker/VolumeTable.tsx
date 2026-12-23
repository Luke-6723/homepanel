import { Database } from 'lucide-react';
import type { ReactNode } from 'react';

import { removeVolume } from './api';
import type { Volume } from './api';
import { usedBy } from './describe';
import { RowRemoval } from './RowRemoval';
import { Table, TableCell, TableHead, TableRow, TableRowHead } from '../../components/ui/table';
import { EmptyState } from '../../components/EmptyState';
import { Card } from '../../components/ui/card';

export function VolumeTable({ volumes }: { volumes: Volume[] }): ReactNode {
  if (volumes.length === 0) {
    return (
      <Card>
        <EmptyState Icon={Database}>
          There are no volumes. They appear when a stack that uses one starts.
        </EmptyState>
      </Card>
    );
  }

  return (
    <Card className="overflow-hidden">
      <Table>
        <thead>
          <tr>
            <TableHead>Volume</TableHead>
            <TableHead>Used by</TableHead>
            <TableHead className="w-16">
              <span className="visually-hidden">Actions</span>
            </TableHead>
          </tr>
        </thead>
        <tbody>
          {volumes.map(({ name, stack, used_by: users }) => (
            <TableRow key={name}>
              <TableRowHead>
                {name}
                {stack !== null && <span className="block font-normal text-muted-foreground">Stack {stack}</span>}
              </TableRowHead>
              <TableCell>{usedBy(users)}</TableCell>
              <TableCell className="text-right">
                {users.length === 0 && (
                  <RowRemoval
                    kind="volume"
                    name={name}
                    needsTyping
                    onConfirm={(typed) => removeVolume(name, typed)}
                  >
                    <p>
                      Everything stored in the volume <strong>{name}</strong> will be lost. This
                      cannot be undone.
                    </p>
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
