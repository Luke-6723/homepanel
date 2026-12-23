import { useCallback, useState } from 'react';
import type { ReactNode } from 'react';
import { Route, Routes, useLocation } from 'react-router';

import { PageTitle } from '../../components/PageTitle';
import { CardSkeleton } from '../../components/Skeleton';
import { ResourceView } from '../../components/ResourceView';
import { Card } from '../../components/ui/card';
import { ViewTabs } from '../../components/ViewTabs';
import { Notice } from '../../components/Notice';
import type { LoadOptions } from '../../lib/api';
import { isLoading, useResource } from '../../lib/useResource';
import { NotFoundPage } from '../../pages/NotFoundPage';
import { fetchOverview } from './api';
import type { Overview } from './api';
import { describeStorage } from './describe';
import { CheckButton, DiskList } from './DiskList';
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
    <Notice variant="error" role="alert" title="A RAID is not complete">
      {raids.map((raid) => (
        <p key={raid.name}>
          {raid.name} ({raid.level}): {raid.missing_disks} missing or not in sync yet. Replace the
          failed disk before another one fails.
        </p>
      ))}
    </Notice>
  );
}

interface StorageViewProps {
  overview: Overview;
  onChanged: () => void;
}

function Pools({ overview, onChanged }: StorageViewProps): ReactNode {
  const candidates = overview.filesystems.filter((filesystem) => filesystem.can_join_pool);
  if (overview.pools.length === 0) {
    return (
      <Card className="p-5 text-sm">
        <p>This server has no mergerfs pool. A pool joins several disks into one folder.</p>
      </Card>
    );
  }

  return overview.pools.map((pool) => (
    <PoolSection
      key={pool.mount_point}
      pool={pool}
      candidates={candidates}
      onChanged={onChanged}
    />
  ));
}

interface StorageTabsProps {
  disks?: number;
  filesystems?: number;
}

function StorageTabs({ disks, filesystems }: StorageTabsProps): ReactNode {
  return (
    <ViewTabs
      label="Storage"
      views={[
        { to: '/storage', name: 'Pool' },
        { to: '/storage/disks', name: 'Disks', count: disks },
        { to: '/storage/filesystems', name: 'Filesystems', count: filesystems },
      ]}
    />
  );
}

function StorageState(props: StorageViewProps): ReactNode {
  const { overview, onChanged } = props;

  return (
    <>
      {overview.preparation !== null && <PreparationNotice preparation={overview.preparation} />}
      {overview.degraded_raids.length > 0 && <DegradedRaids raids={overview.degraded_raids} />}
      <StorageTabs disks={overview.disks.length} filesystems={overview.filesystems.length} />
      <Routes>
        <Route index element={<Pools {...props} />} />
        <Route path="disks" element={<DiskList overview={overview} onChanged={onChanged} />} />
        <Route
          path="filesystems"
          element={<FilesystemTable filesystems={overview.filesystems} />}
        />
        <Route path="*" element={<NotFoundPage />} />
      </Routes>
    </>
  );
}

export function StoragePage(): ReactNode {
  const { pathname } = useLocation();
  const [refreshMs, setRefreshMs] = useState(REFRESH_MS);
  const load = useCallback(async (options: LoadOptions) => {
    const overview = await fetchOverview(options);
    setRefreshMs(refreshFor(overview));
    return overview;
  }, []);
  const storage = useResource(load, refreshMs);
  const canCheck = pathname === '/storage/disks' && storage.data?.can_read_health === true;

  return (
    <>
      <PageTitle
        area="Storage"
        isLoading={isLoading(storage)}
        action={canCheck && <CheckButton onChanged={storage.reload} />}
      >
        {describeStorage(storage.data)}
      </PageTitle>
      <ResourceView
        resource={storage}
        name="storage"
        skeleton={
          <>
            <StorageTabs />
            <CardSkeleton />
          </>
        }
      >
        {(overview) => <StorageState overview={overview} onChanged={storage.reload} />}
      </ResourceView>
    </>
  );
}
