import type { ReactNode } from 'react';

import { Time } from '../../components/Time';
import { Section } from '../../components/Section';
import { Badge } from '../../components/ui/badge';
import type { BadgeVariant } from '../../components/ui/badge';
import { CardPanel } from '../../components/ui/card';
import type { Run } from './api';
import { softwareNames } from './api';
import { RunOutput } from './RunOutput';

const stateNames: Record<Run['state'], string> = {
  running: 'Running',
  succeeded: 'Done',
  failed: 'Failed',
  interrupted: 'Stopped early',
};

const stateVariants: Record<Run['state'], BadgeVariant> = {
  running: 'neutral',
  succeeded: 'success',
  failed: 'error',
  interrupted: 'error',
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
    <Section title="Latest installation">
      <CardPanel className="flex flex-col gap-3 text-sm">
        <p className="flex flex-wrap items-center gap-3">
          <Badge variant={stateVariants[run.state]} role="status">
            {stateNames[run.state]}
          </Badge>
          <span>{describeWork(run.work)}</span>
          <span className="text-sm text-muted-foreground">
            Started <Time at={run.started_at} />
          </span>
        </p>
        {run.state === 'running' && (
          <p className="text-sm text-muted-foreground">
            You can close this page. The installation goes on, and the output stays here.
          </p>
        )}
        {run.state === 'interrupted' && (
          <p>It stopped before it was done. Install the updates again to finish it.</p>
        )}
        {run.kept_files.length > 0 && (
          <div>
            <p>
              These settings files were changed on this server, so your version was kept. The new
              version is beside it:
            </p>
            <ul className="mt-1 list-disc pl-5 wrap-anywhere">
              {run.kept_files.map((file) => (
                <li key={file}>{file}</li>
              ))}
            </ul>
          </div>
        )}
        <RunOutput run={run} />
      </CardPanel>
    </Section>
  );
}
