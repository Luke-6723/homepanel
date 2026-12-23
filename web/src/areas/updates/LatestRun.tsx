import type { ReactNode } from 'react';

import { Time } from '../../components/Time';
import type { Run } from './api';
import { softwareNames } from './api';
import { RunOutput } from './RunOutput';

const stateNames: Record<Run['state'], string> = {
  running: 'Running',
  succeeded: 'Done',
  failed: 'Failed',
  interrupted: 'Stopped early',
};

const stateClasses: Record<Run['state'], string> = {
  running: 'tag',
  succeeded: 'tag',
  failed: 'tag failed',
  interrupted: 'tag failed',
};

function describeWork(work: Run['work']): string {
  if (work.type === 'software') {
    return `Installation of ${softwareNames[work.value]}`;
  }
  if (work.value === 'security') {
    return 'Security updates';
  }

  return 'All updates';
}

export function LatestRun({ run }: { run: Run }): ReactNode {
  return (
    <section className="stack">
      <h2>Latest installation</h2>
      <p className="row">
        <span className={stateClasses[run.state]} role="status">
          {stateNames[run.state]}
        </span>
        <span>{describeWork(run.work)}</span>
        <span className="secondary">
          Started <Time at={run.started_at} />
        </span>
      </p>
      {run.state === 'running' && (
        <p className="secondary">
          You can close this page. The installation goes on, and the output stays here.
        </p>
      )}
      {run.state === 'interrupted' && (
        <p>It stopped before it was done. Install the updates again to finish it.</p>
      )}
      {run.kept_files.length > 0 && (
        <div>
          <p>These settings files were changed on this server, so your version was kept. The new version is beside it:</p>
          <ul>
            {run.kept_files.map((file) => (
              <li key={file}>{file}</li>
            ))}
          </ul>
        </div>
      )}
      <RunOutput run={run} />
    </section>
  );
}
