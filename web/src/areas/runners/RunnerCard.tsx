import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { Badge } from '../../components/ui/badge';
import type { BadgeVariant } from '../../components/ui/badge';
import { Card } from '../../components/ui/card';
import { UsageBar } from '../../components/UsageBar';
import { formatSmallMemory } from '../overview/readings';
import type { Job, Runner } from './api';
import { formatAgo, results, tookText } from './jobText';

const HIGH_SHARE = 0.9;

const statuses: Record<Runner['status'], { name: string; variant: BadgeVariant; detail: string }> = {
  stopped: { name: 'Stopped', variant: 'error', detail: 'The service does not run' },
  offline: { name: 'Offline', variant: 'warning', detail: 'No connection to GitHub' },
  idle: { name: 'Idle', variant: 'neutral', detail: 'Waiting for a job' },
  busy: { name: 'Busy', variant: 'info', detail: '' },
};

function lastJobText(job: Job | null, now: number): string {
  if (job === null) {
    return 'No job in the last 7 days';
  }
  const result = results[job.result].name.toLowerCase();
  if (job.finished_at === null) {
    return `Last: ${job.name}, ${result}`;
  }

  return `Last: ${job.name}, ${result} ${formatAgo(now - job.finished_at)}`;
}

function CurrentWork({ runner, now }: { runner: Runner; now: number }): ReactNode {
  const { job, status } = runner;
  if (job?.result === 'running') {
    return (
      <div>
        <p className="line-clamp-2 text-xl font-semibold tracking-tight wrap-anywhere">
          {job.name}
        </p>
        <p className="text-sm text-muted-foreground">Running for {tookText(job, now)}</p>
      </div>
    );
  }

  return (
    <div>
      <p className="text-xl font-semibold tracking-tight">No job</p>
      <p className="text-sm text-muted-foreground">{statuses[status].detail}</p>
    </div>
  );
}

function MemoryValue({ runner }: { runner: Runner }): ReactNode {
  const { memory_bytes: used, memory_limit_bytes: limit, memory_peak_bytes: peak } = runner;
  if (used === null) {
    return null;
  }

  return (
    <div className="grid grid-cols-[auto_1fr] gap-x-2 gap-y-1.5">
      <dt className="text-muted-foreground">Memory</dt>
      <dd className="text-right tabular-nums">
        {formatSmallMemory(used)}
        {limit !== null && ` of ${formatSmallMemory(limit)}`}
      </dd>
      <dd className="col-span-2 flex flex-col gap-1.5 text-muted-foreground tabular-nums">
        {limit !== null && <UsageBar share={used / limit} isHigh={used / limit > HIGH_SHARE} />}
        {peak !== null && <span>Highest {formatSmallMemory(peak)}</span>}
      </dd>
    </div>
  );
}

function ProcessorValue({ busy, threads }: { busy: number | null; threads: number }): ReactNode {
  return (
    <div className="flex justify-between gap-2">
      <dt className="text-muted-foreground">Processor</dt>
      <dd className="tabular-nums">
        {busy === null && 'Measuring'}
        {busy !== null && `${busy.toFixed(1)} of ${String(threads)} threads`}
      </dd>
    </div>
  );
}

interface RunnerCardProps {
  runner: Runner;
  now: number;
  processorThreads: number;
}

export function RunnerCard({ runner, now, processorThreads }: RunnerCardProps): ReactNode {
  const { name, variant } = statuses[runner.status];
  const isRunningJob = runner.job?.result === 'running';

  return (
    <Card className="gap-3.5 px-5 py-4.5" aria-label={runner.name}>
      <div className="flex items-center justify-between gap-2">
        <h2 className="text-[15px] font-semibold wrap-anywhere">{runner.name}</h2>
        <Badge variant={variant}>{name}</Badge>
      </div>
      <CurrentWork runner={runner} now={now} />
      {runner.status !== 'stopped' && (
        <dl className="flex flex-col gap-3 text-sm">
          <MemoryValue runner={runner} />
          <ProcessorValue busy={runner.busy_threads} threads={processorThreads} />
        </dl>
      )}
      <div className="mt-auto flex flex-wrap items-center justify-between gap-x-4 gap-y-1 border-t pt-3 text-sm text-muted-foreground">
        {!isRunningJob && <p className="wrap-anywhere">{lastJobText(runner.job, now)}</p>}
        <Link
          to={`/logs?unit=${encodeURIComponent(runner.unit)}`}
          aria-label={`Log of ${runner.name}`}
          className="max-sm:py-2.5"
        >
          View log
        </Link>
      </div>
    </Card>
  );
}
