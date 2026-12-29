import { CirclePlay } from 'lucide-react';
import type { ReactNode } from 'react';

import { EmptyState } from '../../components/EmptyState';
import { Section } from '../../components/Section';
import { Time } from '../../components/Time';
import { Badge } from '../../components/ui/badge';
import { Table, TableCell, TableHead, TableRow, TableRowHead } from '../../components/ui/table';
import type { Job } from './api';
import { results, tookText } from './jobText';

function JobRow({ job, now }: { job: Job; now: number }): ReactNode {
  const { name, variant } = results[job.result];

  return (
    <TableRow>
      <TableRowHead>
        {job.name}
        <span className="block font-normal text-muted-foreground sm:hidden">
          {job.runner}, {tookText(job, now)}
          <br />
          <Time at={job.started_at} />
        </span>
      </TableRowHead>
      <TableCell className="max-sm:hidden">{job.runner}</TableCell>
      <TableCell className="max-sm:hidden">
        <Time at={job.started_at} />
      </TableCell>
      <TableCell className="tabular-nums max-sm:hidden">{tookText(job, now)}</TableCell>
      <TableCell>
        <Badge variant={variant}>{name}</Badge>
      </TableCell>
    </TableRow>
  );
}

export function JobsSection({ jobs, now }: { jobs: Job[]; now: number }): ReactNode {
  return (
    <Section title="Recent jobs" description="From the runners' logs of the last 7 days">
      {jobs.length === 0 && <EmptyState Icon={CirclePlay}>No runner has had a job yet.</EmptyState>}
      {jobs.length > 0 && (
        <Table>
          <caption className="visually-hidden">Recent jobs</caption>
          <thead>
            <tr>
              <TableHead>Job</TableHead>
              <TableHead className="max-sm:hidden">Runner</TableHead>
              <TableHead className="max-sm:hidden">Started</TableHead>
              <TableHead className="max-sm:hidden">Took</TableHead>
              <TableHead>Result</TableHead>
            </tr>
          </thead>
          <tbody>
            {jobs.map((job) => (
              <JobRow
                key={`${job.runner} ${String(job.started_at)} ${job.name}`}
                job={job}
                now={now}
              />
            ))}
          </tbody>
        </Table>
      )}
    </Section>
  );
}
