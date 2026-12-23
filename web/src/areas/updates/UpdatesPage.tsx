import { PackageCheck, RefreshCw } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { PageTitle } from '../../components/PageTitle';
import { CardSkeleton } from '../../components/Skeleton';
import { ResourceView } from '../../components/ResourceView';
import { Time } from '../../components/Time';
import { Button } from '../../components/ui/button';
import { EmptyState } from '../../components/EmptyState';
import { Section } from '../../components/Section';
import { CardPanel } from '../../components/ui/card';
import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';
import { countOf } from '../../lib/format';
import { useLive } from '../../lib/useLive';
import { isLoading, useResource } from '../../lib/useResource';
import { fetchUpdates, installUpdates, refreshLists, runPath, runUpdateSchema } from './api';
import type { Scope, UpdatesOverview } from './api';
import { LatestRun } from './LatestRun';
import { PackageTable } from './PackageTable';
import { RestartNotice } from './RestartNotice';

const REFRESH_MS = 60_000;

function titleFor(overview: UpdatesOverview | null, isInstalling: boolean): string {
  if (isInstalling) {
    return 'Installing packages';
  }
  if (overview === null) {
    return 'Updates';
  }

  const upgrades = overview.packages.filter((entry) => entry.installed !== null);
  const security = upgrades.filter((entry) => entry.is_security).length;
  if (security > 0) {
    return `${countOf(security, 'security update is', 'security updates are')} ready`;
  }
  if (upgrades.length > 0) {
    return `${countOf(upgrades.length, 'update is', 'updates are')} ready`;
  }
  if (overview.reboot !== null) {
    return 'The server needs a restart';
  }

  return 'Everything is up to date';
}

interface PackagesProps {
  overview: UpdatesOverview;
  isInstalling: boolean;
  onChanged: () => void;
}

type Action = Scope | 'refresh';

const actions: Record<Action, () => Promise<void>> = {
  all: () => installUpdates('all'),
  security: () => installUpdates('security'),
  refresh: refreshLists,
};

function Packages({ overview, isInstalling, onChanged }: PackagesProps): ReactNode {
  const [busyWith, setBusyWith] = useState<Action | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const isBusy = isInstalling || busyWith !== null;
  const hasSecurity = overview.packages.some((entry) => entry.is_security);
  let installAllVariant: 'default' | 'outline' = 'default';
  if (hasSecurity) {
    installAllVariant = 'outline';
  }

  const start = (action: Action): void => {
    if (isBusy) {
      return;
    }
    setBusyWith(action);
    setError(null);

    actions[action]()
      .catch((reason: unknown) => {
        setError(toApiError(reason));
      })
      .finally(() => {
        setBusyWith(null);
        onChanged();
      });
  };

  return (
    <Section
      title="Packages"
      description={
        <span role="status">
          {busyWith === 'refresh' && 'Checking'}
          {busyWith !== 'refresh' && overview.checked_at !== null && (
            <>
              Last checked <Time at={overview.checked_at} />
            </>
          )}
        </span>
      }
      action={
        <>
          <Button
            aria-disabled={isBusy}
            onClick={() => {
              start('refresh');
            }}
          >
            <RefreshCw />
            Check for updates
          </Button>
          {overview.packages.length > 0 && (
            <Button
              variant={installAllVariant}
              aria-disabled={isBusy}
              onClick={() => {
                start('all');
              }}
            >
              Install all updates
            </Button>
          )}
          {hasSecurity && (
            <Button
              variant="default"
              aria-disabled={isBusy}
              onClick={() => {
                start('security');
              }}
            >
              Install security updates
            </Button>
          )}
        </>
      }
    >
      {error !== null && (
        <CardPanel>
          <ErrorNotice error={error} />
        </CardPanel>
      )}
      {overview.packages.length === 0 && (
        <EmptyState Icon={PackageCheck}>There is nothing to install.</EmptyState>
      )}
      {overview.packages.length > 0 && (
        <>
          <p className="px-5 pb-4 text-sm text-muted-foreground">
            Services that use an updated package restart. Docker is only restarted when Docker
            itself is updated.
          </p>
          <PackageTable packages={overview.packages} />
        </>
      )}
      {overview.held_back.length > 0 && (
        <p className="border-t px-5 py-4 text-sm text-muted-foreground">
          Not installed now, because they are held or Ubuntu releases them step by step:{' '}
          {overview.held_back.join(', ')}.
        </p>
      )}
    </Section>
  );
}

export function UpdatesPage(): ReactNode {
  const updates = useResource(fetchUpdates, REFRESH_MS);
  const live = useLive(runUpdateSchema, runPath);
  const run = live.data?.run ?? null;
  const isInstalling = run?.state === 'running';
  const finishedAt = run?.finished_at;
  const { reload } = updates;

  useEffect(() => {
    if (finishedAt !== undefined) {
      reload();
    }
  }, [finishedAt, reload]);

  return (
    <>
      <PageTitle area="Updates" isLoading={isLoading(updates)}>{titleFor(updates.data, isInstalling)}</PageTitle>
      {run !== null && isInstalling && <LatestRun run={run} />}
      <ResourceView resource={updates} name="packages" skeleton={<CardSkeleton />}>
        {(overview) => (
          <>
            {overview.reboot !== null && (
              <RestartNotice packages={overview.reboot.packages} isInstalling={isInstalling} />
            )}
            <Packages overview={overview} isInstalling={isInstalling} onChanged={reload} />
          </>
        )}
      </ResourceView>
      {live.error !== null && updates.error === null && <ErrorNotice error={live.error} />}
      {run !== null && !isInstalling && <LatestRun run={run} />}
    </>
  );
}
