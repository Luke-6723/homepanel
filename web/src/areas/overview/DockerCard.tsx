import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { ResourceView } from '../../components/ResourceView';
import { RowsSkeleton } from '../../components/Skeleton';
import { Badge } from '../../components/ui/badge';
import type { BadgeVariant } from '../../components/ui/badge';
import { Button } from '../../components/ui/button';
import { Card, CardHeader, CardPanel, CardTitle } from '../../components/ui/card';
import { useLive } from '../../lib/useLive';
import { overviewPath, overviewSchema } from '../docker/api';
import type { Container, Overview } from '../docker/api';
import { needsAttention, runningCount, titleFor } from '../docker/describe';
import { withoutRepeatedError } from './lostConnection';

interface Status {
  name: string;
  variant: BadgeVariant;
}

interface Group extends Status {
  key: string;
  title: string;
  containers: Container[];
}

function statusOf(containers: Container[], hasError: boolean): Status {
  const running = containers.filter((container) => container.status === 'running').length;
  if (hasError || containers.some(needsAttention)) {
    return { name: 'Needs attention', variant: 'error' };
  }
  if (running === 0) {
    return { name: 'Stopped', variant: 'neutral' };
  }
  if (running < containers.length) {
    return { name: 'Partly running', variant: 'warning' };
  }

  return { name: 'Running', variant: 'success' };
}

/** Every stack, then every container that belongs to none. */
function groupsOf(overview: Overview): Group[] {
  const stacks = overview.stacks.map(({ name, file_error: fileError }) => {
    const containers = overview.containers.filter((container) => container.stack === name);
    const status = statusOf(containers, fileError !== null);
    return { key: `stack ${name}`, title: name, containers, ...status };
  });
  const stackNames = new Set(overview.stacks.map((stack) => stack.name));
  const others = overview.containers
    .filter((container) => container.stack === null || !stackNames.has(container.stack))
    .map((container) => ({
      key: `container ${container.name}`,
      title: container.name,
      containers: [container],
      ...statusOf([container], false),
    }));

  return [...stacks, ...others];
}

function DockerState({ overview }: { overview: Overview }): ReactNode {
  const groups = groupsOf(overview);
  if (overview.engine !== 'ready') {
    return <p className="pb-2.5 text-sm text-muted-foreground">{titleFor(overview)}.</p>;
  }
  if (groups.length === 0) {
    return <p className="pb-2.5 text-sm text-muted-foreground">There are no containers yet.</p>;
  }

  return (
    <ul>
      {groups.map((group) => (
        <li key={group.key} className="flex items-center gap-3 border-t py-2.5 text-sm">
          <div className="flex-1 wrap-anywhere">
            <p className="font-medium">{group.title}</p>
            <p className="text-muted-foreground">{runningCount(group.containers)}</p>
          </div>
          <Badge variant={group.variant}>{group.name}</Badge>
        </li>
      ))}
    </ul>
  );
}

export function DockerCard({ isLossReported }: { isLossReported: boolean }): ReactNode {
  const docker = useLive(overviewSchema, overviewPath);

  return (
    <Card aria-labelledby="docker-heading">
      <CardHeader>
        <CardTitle id="docker-heading">Docker</CardTitle>
        <Button size="sm" variant="ghost" render={<Link to="/docker" />}>
          View Docker
        </Button>
      </CardHeader>
      <CardPanel className="pb-2.5">
        <ResourceView
          resource={withoutRepeatedError(docker, isLossReported)}
          name="docker"
          skeleton={<RowsSkeleton className="-mx-5" />}
        >
          {(overview) => <DockerState overview={overview} />}
        </ResourceView>
      </CardPanel>
    </Card>
  );
}
