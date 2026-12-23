import { useCallback, useState } from 'react';
import type { ReactNode } from 'react';

import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import type { LoadOptions } from '../../lib/api';
import { useResource } from '../../lib/useResource';
import { fetchOverview } from './api';
import type { Overview } from './api';
import { describeStorage } from './describe';
import { DiskTable } from './DiskTable';
import { FilesystemTable } from './FilesystemTable';
import { PoolSection } from './PoolSection';
import { PreparationNotice } from './PreparationNotice';

const REFRESH_MS = 30_000;
const REFRESH_WHILE_PREPARING_MS = 2000;

function refreshFor(overview: Overview): number {
  if (overview.preparation?.is_finished === false) {
    return REFRESH_WHILE_PREPARING_MS;
  }

  return REFRESH_MS;
}

function DegradedRaids({ raids }: { raids: Overview['degraded_raids'] }): ReactNode {
  return (
    <div className="notice" role="alert">
      <div className="notice-text">
        <strong>A RAID is not complete</strong>
        {raids.map((raid) => (
          <p key={raid.name}>
            {raid.name} ({raid.level}): {raid.missing_disks} missing or not in sync yet. Replace the
            failed disk before another one fails.
          </p>
        ))}
      </div>
    </div>
  );
}

function StorageState({
  overview,
  onChanged,
}: {
  overview: Overview;
  onChanged: () => void;
}): ReactNode {
  const candidates = overview.filesystems.filter((filesystem) => filesystem.can_join_pool);

  return (
    <>
      {overview.preparation !== null && <PreparationNotice preparation={overview.preparation} />}
      {overview.degraded_raids.length > 0 && <DegradedRaids raids={overview.degraded_raids} />}
      {overview.pools.map((pool) => (
        <PoolSection
          key={pool.mount_point}
          pool={pool}
          candidates={candidates}
          onChanged={onChanged}
        />
      ))}
      <DiskTable overview={overview} onChanged={onChanged} />
      <FilesystemTable filesystems={overview.filesystems} />
      {overview.pools.length === 0 && (
        <p className="secondary">
          This server has no mergerfs pool. A pool joins several disks into one folder.
        </p>
      )}
    </>
  );
}

export function StoragePage(): ReactNode {
  const [refreshMs, setRefreshMs] = useState(REFRESH_MS);
  const load = useCallback(async (options: LoadOptions) => {
    const overview = await fetchOverview(options);
    setRefreshMs(refreshFor(overview));
    return overview;
  }, []);
  const storage = useResource(load, refreshMs);

  return (
    <>
      <PageTitle area="Storage">{describeStorage(storage.data)}</PageTitle>
      <ResourceView resource={storage}>
        {(overview) => <StorageState overview={overview} onChanged={storage.reload} />}
      </ResourceView>
    </>
  );
}
