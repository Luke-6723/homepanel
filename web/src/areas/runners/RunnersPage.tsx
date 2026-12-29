import type { ReactNode } from 'react';

import { Notice } from '../../components/Notice';
import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { CardSkeleton } from '../../components/Skeleton';
import { useLive } from '../../lib/useLive';
import { isLoading } from '../../lib/useResource';
import { stateSchema } from './api';
import type { Runner, RunnersState } from './api';
import { JobsSection } from './JobsSection';
import { RunnerCard } from './RunnerCard';

const cardGrid = 'grid grid-cols-[repeat(auto-fit,minmax(min(100%,220px),1fr))] gap-4 max-sm:gap-3';

function namesOf(runners: Runner[]): string {
  return runners.map((runner) => runner.name).join(', ');
}

function titleFor(state: RunnersState | null): string {
  if (state === null) {
    return 'Runners';
  }
  if (state.runners.length === 0) {
    return 'No runner is set up';
  }
  const busy = state.runners.filter((runner) => runner.status === 'busy').length;

  return `${String(busy)} of ${String(state.runners.length)} are running a job`;
}

function Warnings({ runners }: { runners: Runner[] }): ReactNode {
  const stopped = runners.filter((runner) => runner.status === 'stopped');
  const offline = runners.filter((runner) => runner.status === 'offline');
  const short = runners.filter((runner) => runner.memory_kills > 0);

  return (
    <>
      {stopped.length > 0 && (
        <Notice variant="error" title={`Stopped: ${namesOf(stopped)}`}>
          <p>A stopped runner takes no jobs. Start its service on the Services page.</p>
        </Notice>
      )}
      {offline.length > 0 && (
        <Notice title={`Not connected to GitHub: ${namesOf(offline)}`}>
          <p>The runner keeps trying to connect. It takes no jobs until then.</p>
        </Notice>
      )}
      {short.length > 0 && (
        <Notice title={`Reached the memory limit: ${namesOf(short)}`}>
          <p>
            Linux ended a program of a job since the runner started. The job may have failed
            because of that.
          </p>
        </Notice>
      )}
    </>
  );
}

function RunnersContent({ state }: { state: RunnersState }): ReactNode {
  if (state.runners.length === 0) {
    return (
      <Notice variant="info">
        <p>Runners appear here when GitHub&apos;s svc.sh has installed them as a service.</p>
      </Notice>
    );
  }

  return (
    <div className="flex flex-col gap-6">
      <Warnings runners={state.runners} />
      <div className="flex flex-col gap-3">
        <div className={cardGrid}>
          {state.runners.map((runner) => (
            <RunnerCard
              key={runner.unit}
              runner={runner}
              now={state.now}
              processorThreads={state.processor_threads}
            />
          ))}
        </div>
        <p className="text-sm text-muted-foreground">
          Memory and processor do not include containers that a job starts in Docker.
        </p>
      </div>
      <JobsSection jobs={state.jobs} now={state.now} />
    </div>
  );
}

export function RunnersPage(): ReactNode {
  const live = useLive(stateSchema, '/runners/live');

  return (
    <>
      <PageTitle area="Runners" isLoading={isLoading(live)}>
        {titleFor(live.data)}
      </PageTitle>
      <ResourceView
        resource={live}
        name="runners"
        skeleton={
          <div className="flex flex-col gap-6">
            <div className={cardGrid}>
              <CardSkeleton hasRows={false} className="min-h-72" />
              <CardSkeleton hasRows={false} className="min-h-72" />
            </div>
            <CardSkeleton />
          </div>
        }
      >
        {(state) => <RunnersContent state={state} />}
      </ResourceView>
    </>
  );
}
