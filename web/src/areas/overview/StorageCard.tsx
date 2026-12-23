import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { ResourceView } from '../../components/ResourceView';
import { RowsSkeleton } from '../../components/Skeleton';
import { Button } from '../../components/ui/button';
import { Card, CardHeader, CardPanel, CardTitle } from '../../components/ui/card';
import { useResource } from '../../lib/useResource';
import { fetchOverview } from '../storage/api';
import type { Overview } from '../storage/api';
import { diskTitle } from '../storage/describe';
import { HealthBadge } from '../storage/HealthBadge';
import { SpaceUse } from '../storage/SpaceUse';
import { withoutRepeatedError } from './lostConnection';
import { formatCelsius } from './readings';

const REFRESH_MS = 30_000;

function StorageState({ overview }: { overview: Overview }): ReactNode {
  if (overview.disks.length === 0) {
    return <p className="text-sm text-muted-foreground">No disks were found.</p>;
  }

  return (
    <div className="flex flex-col gap-4">
      {overview.pools.map((pool) => (
        <div key={pool.mount_point} className="flex flex-col gap-2 text-sm">
          <p className="font-medium">{pool.mount_point}</p>
          <SpaceUse space={pool.space} />
        </div>
      ))}
      <ul>
        {overview.disks.map((disk) => {
          const celsius = disk.health.reading?.celsius ?? null;

          return (
            <li key={disk.name} className="flex items-center gap-3 border-t py-2.5 text-sm">
              <div className="flex-1 wrap-anywhere">
                <span className="font-medium">{disk.name}</span>{' '}
                <span className="text-muted-foreground">{diskTitle(disk)}</span>
              </div>
              {celsius !== null && !disk.health.is_asleep && (
                <span className="text-muted-foreground tabular-nums">{formatCelsius(celsius)}</span>
              )}
              <HealthBadge disk={disk} />
            </li>
          );
        })}
      </ul>
    </div>
  );
}

export function StorageCard({ isLossReported }: { isLossReported: boolean }): ReactNode {
  const storage = useResource(fetchOverview, REFRESH_MS);

  return (
    <Card aria-labelledby="storage-heading">
      <CardHeader>
        <CardTitle id="storage-heading">Disks</CardTitle>
        <Button size="sm" variant="ghost" render={<Link to="/storage" />}>
          View storage
        </Button>
      </CardHeader>
      <CardPanel className="pb-2.5">
        <ResourceView
          resource={withoutRepeatedError(storage, isLossReported)}
          name="storage"
          skeleton={<RowsSkeleton className="-mx-5" />}
        >
          {(overview) => <StorageState overview={overview} />}
        </ResourceView>
      </CardPanel>
    </Card>
  );
}
