import type { ReactNode } from 'react';

import type { PendingPackage } from './api';
import { Badge } from '../../components/ui/badge';
import { Table, TableCell, TableHead, TableRow, TableRowHead } from '../../components/ui/table';

function PackageRow({ entry }: { entry: PendingPackage }): ReactNode {
  return (
    <TableRow>
      <TableRowHead>
        {entry.name}
        <span className="block font-normal text-muted-foreground">
          {entry.installed !== null && `${entry.installed} to ${entry.available}`}
          {entry.installed === null && `${entry.available}, needed by another package`}
        </span>
      </TableRowHead>
      <TableCell>
        {entry.is_security && <Badge variant="warning">Security</Badge>}
        {!entry.is_security && entry.installed !== null && <Badge>Normal</Badge>}
        {!entry.is_security && entry.installed === null && <Badge>New</Badge>}
      </TableCell>
    </TableRow>
  );
}

export function PackageTable({ packages }: { packages: PendingPackage[] }): ReactNode {
  return (
    <Table>
      <caption className="visually-hidden">Packages to install, security updates first</caption>
      <thead>
        <tr>
          <TableHead>Package</TableHead>
          <TableHead className="w-28">
            Kind
          </TableHead>
        </tr>
      </thead>
      <tbody>
        {packages.map((entry) => (
          <PackageRow key={entry.name} entry={entry} />
        ))}
      </tbody>
    </Table>
  );
}
