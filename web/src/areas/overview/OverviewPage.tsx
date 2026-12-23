import { useCallback } from 'react';
import type { ReactNode } from 'react';

import { PageTitle } from '../../components/PageTitle';
import { CardSkeleton, RowsSkeleton } from '../../components/Skeleton';
import { ResourceView } from '../../components/ResourceView';
import { Card } from '../../components/ui/card';
import type { LoadOptions } from '../../lib/api';
import { fetchHistory, liveReadingsSchema } from '../../lib/metrics';
import type { Problem } from '../../lib/schemas';
import { useLive } from '../../lib/useLive';
import { isLoading, useResource } from '../../lib/useResource';
import type { Resource } from '../../lib/useResource';
import { DockerCard } from './DockerCard';
import { HistorySection } from './HistorySection';
import { LiveValues } from './LiveValues';
import { ProblemList } from './ProblemList';
import { withoutRepeatedError } from './lostConnection';
import { StorageCard } from './StorageCard';
import { useProblems } from './useProblems';

const RECENT_REFRESH_MS = 60_000;

function titleFor({ data, error }: Resource<Problem[]>): string {
  if (data === null || error !== null) {
    return 'Overview';
  }
  if (data.length === 0) {
    return 'Nothing needs attention';
  }
  if (data.length === 1) {
    return '1 thing needs attention';
  }

  return `${String(data.length)} things need attention`;
}

function ValuesSkeleton(): ReactNode {
  return (
    <div className="grid auto-rows-fr grid-cols-[repeat(auto-fit,minmax(min(100%,270px),1fr))] gap-4 max-sm:grid-cols-2 max-sm:gap-3">
      {['processor', 'memory', 'temperature', 'network', 'disks', 'uptime'].map((name) => (
        <CardSkeleton key={name} hasRows={false} className="min-h-36" />
      ))}
    </div>
  );
}

export function OverviewPage(): ReactNode {
  const problems = useProblems();
  const live = useLive(liveReadingsSchema, '/metrics/live');
  const loadRecent = useCallback((options: LoadOptions) => fetchHistory('hour', options), []);
  const recent = useResource(loadRecent, RECENT_REFRESH_MS);
  const isLossReported = problems.error?.isDisconnected === true;

  return (
    <>
      <PageTitle area="Overview" isLoading={isLoading(problems)}>{titleFor(problems)}</PageTitle>
      <section aria-label="Problems">
        <ResourceView
          resource={problems}
          name="problems"
          skeleton={<Card className="overflow-hidden"><RowsSkeleton className="-mt-px" /></Card>}
        >
          {(loaded) => <ProblemList problems={loaded} />}
        </ResourceView>
      </section>
      <section aria-label="Right now">
        <ResourceView
          resource={withoutRepeatedError(live, isLossReported)}
          name="values"
          skeleton={<ValuesSkeleton />}
        >
          {(readings) => <LiveValues readings={readings} recent={recent.data} />}
        </ResourceView>
      </section>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,420px),1fr))] items-start gap-4">
        <StorageCard isLossReported={isLossReported} />
        <DockerCard isLossReported={isLossReported} />
      </div>
      <HistorySection />
    </>
  );
}
