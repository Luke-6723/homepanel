import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Button } from '../../components/ui/button';
import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';
import { useLive } from '../../lib/useLive';
import { installSoftware, runPath, runUpdateSchema, softwareNames } from './api';
import type { Run, Software } from './api';
import { RunOutput } from './RunOutput';

interface InstallSoftwareProps {
  software: Software;
  /** Called once the software is there. Usually this loads the page's data again. */
  onInstalled: () => void;
}

function isFor(run: Run, software: Software): boolean {
  return run.work.type === 'software' && run.work.value === software;
}

/** Says that an optional part of the server is missing, and installs it. */
export function InstallSoftware({ software, onInstalled }: InstallSoftwareProps): ReactNode {
  const live = useLive(runUpdateSchema, runPath);
  const [error, setError] = useState<ApiError | null>(null);
  const [isStarting, setIsStarting] = useState(false);
  const wasRunning = useRef(false);
  const name = softwareNames[software];

  let run = live.data?.run ?? null;
  if (run !== null && !isFor(run, software)) {
    run = null;
  }
  const state = run?.state;
  const isRunning = state === 'running';
  const isBusy = isRunning || isStarting;

  useEffect(() => {
    if (wasRunning.current && state === 'succeeded') {
      onInstalled();
    }
    wasRunning.current = state === 'running';
  }, [state, onInstalled]);

  const install = (): void => {
    if (isBusy) {
      return;
    }
    setIsStarting(true);
    setError(null);

    installSoftware(software)
      .catch((reason: unknown) => {
        setError(toApiError(reason));
      })
      .finally(() => {
        setIsStarting(false);
      });
  };

  return (
    <div className="flex flex-col gap-3.5">
      <p>This needs {name}, which is not installed on this server.</p>
      {error !== null && <ErrorNotice error={error} />}
      <div className="flex flex-wrap items-center gap-3">
        <Button variant="default" aria-disabled={isBusy} onClick={install}>
          Install {name}
        </Button>
        <span role="status">
          {isRunning && 'Installing'}
          {(state === 'failed' || state === 'interrupted') && 'The last installation failed'}
        </span>
      </div>
      {run !== null && state !== 'succeeded' && <RunOutput run={run} />}
    </div>
  );
}
