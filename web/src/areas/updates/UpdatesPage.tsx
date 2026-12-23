import { useEffect, useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { Time } from '../../components/Time';
import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';
import { countOf } from '../../lib/format';
import { useLive } from '../../lib/useLive';
import { useResource } from '../../lib/useResource';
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

interface InstallButtonsProps {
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

function InstallButtons({ overview, isInstalling, onChanged }: InstallButtonsProps): ReactNode {
  const [busyWith, setBusyWith] = useState<Action | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const isBusy = isInstalling || busyWith !== null;
  const hasSecurity = overview.packages.some((entry) => entry.is_security);
  let installAllClass = 'primary';
  if (hasSecurity) {
    installAllClass = '';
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
    <>
      <div className="row">
        {hasSecurity && (
          <button
            type="button"
            className="primary"
            aria-disabled={isBusy}
            onClick={() => {
              start('security');
            }}
          >
            Install security updates
          </button>
        )}
        {overview.packages.length > 0 && (
          <button
            type="button"
            className={installAllClass}
            aria-disabled={isBusy}
            onClick={() => {
              start('all');
            }}
          >
            Install all updates
          </button>
        )}
        <button
          type="button"
          aria-disabled={isBusy}
          onClick={() => {
            start('refresh');
          }}
        >
          Check for updates
        </button>
        <span role="status" className="secondary">
          {busyWith === 'refresh' && 'Checking'}
          {busyWith !== 'refresh' && overview.checked_at !== null && (
            <>
              Last checked <Time at={overview.checked_at} />
            </>
          )}
        </span>
      </div>
      {error !== null && <ErrorNotice error={error} />}
    </>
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
      <PageTitle area="Updates">{titleFor(updates.data, isInstalling)}</PageTitle>
      {run !== null && isInstalling && <LatestRun run={run} />}
      <ResourceView resource={updates}>
        {(overview) => (
          <>
            {overview.reboot !== null && (
              <RestartNotice packages={overview.reboot.packages} isInstalling={isInstalling} />
            )}
            <InstallButtons overview={overview} isInstalling={isInstalling} onChanged={reload} />
            {overview.packages.length > 0 && (
              <>
                <p className="secondary">
                  Services that use an updated package restart. Docker is only restarted when Docker
                  itself is updated.
                </p>
                <PackageTable packages={overview.packages} />
              </>
            )}
            {overview.held_back.length > 0 && (
              <p className="secondary">
                Not installed now, because they are held or Ubuntu releases them step by step:{' '}
                {overview.held_back.join(', ')}.
              </p>
            )}
          </>
        )}
      </ResourceView>
      {live.error !== null && updates.error === null && <ErrorNotice error={live.error} />}
      {run !== null && !isInstalling && <LatestRun run={run} />}
    </>
  );
}
