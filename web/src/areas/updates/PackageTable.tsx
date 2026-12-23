import type { ReactNode } from 'react';

import type { PendingPackage } from './api';

function PackageRow({ entry }: { entry: PendingPackage }): ReactNode {
  return (
    <tr>
      <th scope="row">
        {entry.name}
        <span className="version line">
          {entry.installed !== null && `${entry.installed} to ${entry.available}`}
          {entry.installed === null && `${entry.available}, needed by another package`}
        </span>
      </th>
      <td>
        {entry.is_security && <span className="tag warning">Security</span>}
        {!entry.is_security && entry.installed !== null && <span className="tag">Normal</span>}
        {!entry.is_security && entry.installed === null && <span className="tag">New</span>}
      </td>
    </tr>
  );
}

export function PackageTable({ packages }: { packages: PendingPackage[] }): ReactNode {
  return (
    <table>
      <caption className="visually-hidden">Packages to install, security updates first</caption>
      <thead>
        <tr>
          <th scope="col">Package</th>
          <th scope="col" className="action">
            Kind
          </th>
        </tr>
      </thead>
      <tbody>
        {packages.map((entry) => (
          <PackageRow key={entry.name} entry={entry} />
        ))}
      </tbody>
    </table>
  );
}
