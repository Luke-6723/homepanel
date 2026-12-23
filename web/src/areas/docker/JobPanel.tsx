import type { ReactNode } from 'react';

import { ResourceView } from '../../components/ResourceView';
import { Skeleton } from '../../components/Skeleton';
import { Section } from '../../components/Section';
import { CardPanel } from '../../components/ui/card';
import { useLive } from '../../lib/useLive';
import { jobPath, jobSchema } from './api';
import type { JobSummary } from './api';
import { OutputBox } from './OutputBox';

const statusTexts: Record<JobSummary['status'], string> = {
  running: 'In progress. It goes on if you leave this page.',
  succeeded: 'Done',
  failed: 'Failed. The end of the output says why.',
  interrupted:
    'Interrupted, because homepanel stopped while it was running. Part of it may be done. Check the containers below, then do it again.',
};

export function JobPanel({ job }: { job: JobSummary }): ReactNode {
  const live = useLive(jobSchema, jobPath(job.id));

  return (
    <Section title={`Last action: ${job.title}`}>
      <CardPanel className="flex flex-col gap-3 text-sm">
        <p role="status">{statusTexts[job.status]}</p>
        <ResourceView
          resource={live}
          name="job"
          skeleton={<Skeleton className="h-40 rounded-lg" />}
        >
          {(loaded) => <OutputBox label={`Output of ${job.title}`} text={loaded.output} />}
        </ResourceView>
      </CardPanel>
    </Section>
  );
}
