import { CircleCheck, CircleX, TriangleAlert } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { Button } from '../../components/ui/button';
import { Card } from '../../components/ui/card';
import { cn } from '../../components/ui/cn';
import type { Problem } from '../../lib/schemas';
import { areas } from '../registry';

const pathOfKind: Record<Problem['kind'], string> = {
  disk_health: 'storage/disks',
  disk_space: 'storage',
  temperature: 'storage',
  no_redundancy: 'storage',
  storage_missing: 'storage',
  failed_unit: 'services',
  stopped_container: 'docker',
  security_updates: 'updates',
  reboot_needed: 'updates',
  no_alert_channel: 'alerts',
  alert_delivery: 'alerts',
  remote_access: 'remote-access',
};

const severities: Record<Problem['severity'], { name: string; Icon: LucideIcon; classes: string }> =
  {
    failed: {
      name: 'Failed',
      Icon: CircleX,
      classes: 'bg-destructive/16 text-destructive-foreground',
    },
    warning: {
      name: 'Warning',
      Icon: TriangleAlert,
      classes: 'bg-warning/14 text-warning-foreground',
    },
  };

function AreaLink({ problem }: { problem: Problem }): ReactNode {
  // The processor has no area of its own: its temperature is on this page.
  const isShownHere = problem.kind === 'temperature' && problem.subject === 'processor';
  const path = pathOfKind[problem.kind];
  const area = areas.find((candidate) => candidate.path === path.split('/')[0]);
  if (isShownHere || area === undefined) {
    return null;
  }

  return (
    <Button size="sm" render={<Link to={`/${path}`} />}>
      Open {area.name}
      <span className="visually-hidden"> for {problem.title}</span>
    </Button>
  );
}

function ProblemRow({ problem }: { problem: Problem }): ReactNode {
  const { name, Icon, classes } = severities[problem.severity];

  return (
    <li className="flex flex-wrap items-center gap-x-4 gap-y-3 px-5 py-3.5 not-first:border-t">
      <span className={cn('grid size-9 shrink-0 place-content-center rounded-lg', classes)}>
        <Icon className="size-4.5" />
      </span>
      <div className="flex-[1_1_220px] text-sm wrap-anywhere">
        <p className="font-semibold">
          <span className="visually-hidden">{name}</span> <span>{problem.title}</span>
        </p>
        {problem.detail !== '' && <p className="text-muted-foreground">{problem.detail}</p>}
      </div>
      <AreaLink problem={problem} />
    </li>
  );
}

export function ProblemList({ problems }: { problems: Problem[] }): ReactNode {
  if (problems.length === 0) {
    return (
      <Card className="flex-row items-center gap-3 px-5 py-3.5 text-sm">
        <CircleCheck className="size-4.5 shrink-0 text-success-foreground" />
        <p>No problems were found. If something needs you, it will be listed here first.</p>
      </Card>
    );
  }

  return (
    <Card>
      <ul>
        {problems.map((problem) => (
          <ProblemRow key={`${problem.kind} ${problem.subject}`} problem={problem} />
        ))}
      </ul>
    </Card>
  );
}
