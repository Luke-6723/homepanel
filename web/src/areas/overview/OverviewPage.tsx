import type { ReactNode } from 'react';

import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { liveReadingsSchema } from '../../lib/metrics';
import type { Problem } from '../../lib/schemas';
import { useLive } from '../../lib/useLive';
import type { Resource } from '../../lib/useResource';
import { HistorySection } from './HistorySection';
import { LiveValues } from './LiveValues';
import { ProblemList } from './ProblemList';
import { useProblems } from './useProblems';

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

/** One lost connection stops every part of the page, so it is reported only once. */
function withoutRepeatedError<T>(resource: Resource<T>, isReported: boolean): Resource<T> {
  if (isReported && resource.error?.isDisconnected === true) {
    return { ...resource, error: null };
  }

  return resource;
}

export function OverviewPage(): ReactNode {
  const problems = useProblems();
  const live = useLive(liveReadingsSchema, '/metrics/live');
  const isLossReported = problems.error?.isDisconnected === true;

  return (
    <>
      <PageTitle area="Overview">{titleFor(problems)}</PageTitle>
      <section aria-label="Problems">
        <ResourceView resource={problems}>
          {(loaded) => <ProblemList problems={loaded} />}
        </ResourceView>
      </section>
      <section className="overview-section" aria-labelledby="live-heading">
        <h2 id="live-heading">Right now</h2>
        <ResourceView resource={withoutRepeatedError(live, isLossReported)}>
          {(readings) => <LiveValues readings={readings} />}
        </ResourceView>
      </section>
      <HistorySection />
    </>
  );
}
