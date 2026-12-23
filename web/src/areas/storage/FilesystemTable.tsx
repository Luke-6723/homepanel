import type { ReactNode } from 'react';

import { Card, CardHeader, CardTitle } from '../../components/ui/card';
import {
  Table,
  TableCell,
  TableHead,
  TableRow,
  TableRowHead,
} from '../../components/ui/table';
import type { Filesystem } from './api';
import { SpaceUse } from './SpaceUse';

export function FilesystemTable({ filesystems }: { filesystems: Filesystem[] }): ReactNode {
  return (
    <Card aria-labelledby="filesystems">
      <CardHeader>
        <CardTitle id="filesystems">Mounted filesystems</CardTitle>
      </CardHeader>
      {filesystems.length === 0 && <p className="px-5 pb-5 text-sm">No disk is mounted.</p>}
      {filesystems.length > 0 && (
        <Table>
          <caption className="visually-hidden">Mounted filesystems and how full they are</caption>
          <thead>
            <tr>
              <TableHead>Mounted at</TableHead>
              <TableHead className="max-sm:hidden">Type</TableHead>
              <TableHead className="max-sm:hidden">Disk</TableHead>
              <TableHead className="w-1/2">Use</TableHead>
            </tr>
          </thead>
          <tbody>
            {filesystems.map((filesystem) => (
              <TableRow key={filesystem.mount_point}>
                <TableRowHead>{filesystem.mount_point}</TableRowHead>
                <TableCell className="text-muted-foreground max-sm:hidden">
                  {filesystem.kind}
                </TableCell>
                <TableCell className="text-muted-foreground max-sm:hidden">
                  {filesystem.disk ?? 'Several disks'}
                </TableCell>
                <TableCell>
                  <SpaceUse space={filesystem.space} />
                </TableCell>
              </TableRow>
            ))}
          </tbody>
        </Table>
      )}
    </Card>
  );
}
