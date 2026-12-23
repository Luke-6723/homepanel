import { FileInput, Plus, SquareStack } from 'lucide-react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { EmptyState } from '../../components/EmptyState';
import { Notice } from '../../components/Notice';
import { Section } from '../../components/Section';
import { Badge } from '../../components/ui/badge';
import { Button } from '../../components/ui/button';
import { Table, TableCell, TableHead, TableRow, TableRowHead } from '../../components/ui/table';
import type { Overview, Stack } from './api';
import { needsAttention, runningCount } from './describe';

function StackRow({ stack, overview }: { stack: Stack; overview: Overview }): ReactNode {
  const { name, path } = stack;
  const containers = overview.containers.filter((container) => container.stack === name);
  const job = overview.jobs.findLast((known) => known.stack === name);
  const isFailing = stack.file_error !== null || containers.some(needsAttention);

  return (
    <TableRow>
      <TableRowHead>
        {name}
        {path !== null && (
          <span className="block font-normal text-muted-foreground">{path}</span>
        )}
      </TableRowHead>
      <TableCell className="wrap-anywhere">
        {runningCount(containers)}
        {job?.status === 'running' && (
          <span className="block text-muted-foreground">Now: {job.title}</span>
        )}
        {(isFailing || job?.status === 'interrupted') && (
          <span className="mt-1 flex flex-wrap items-center gap-1.5">
            {isFailing && <Badge variant="error">Needs attention</Badge>}
            {job?.status === 'interrupted' && (
              <>
                <Badge variant="error">Interrupted</Badge>
                <span className="text-muted-foreground">{job.title}</span>
              </>
            )}
          </span>
        )}
      </TableCell>
      <TableCell className="text-right">
        {stack.is_managed && (
          <Button
            size="sm"
            render={<Link to={`/docker/stacks/${name}`} aria-label={`Open ${name}`} />}
          >
            Open
          </Button>
        )}
        {!stack.is_managed && path !== null && (
          <Button
            size="sm"
            render={
              <Link
                to={`/docker/import-stack?path=${encodeURIComponent(path)}`}
                aria-label={`Import ${name}`}
              />
            }
          >
            Import
          </Button>
        )}
      </TableCell>
    </TableRow>
  );
}

export function StackTable({ overview }: { overview: Overview }): ReactNode {
  return (
    <>
      {!overview.has_compose && (
        <Notice title="Docker Compose is missing">
          <p>
            Stacks cannot be changed without it. It is a plugin that comes from where Docker came
            from.
          </p>
        </Notice>
      )}
      <Section
        title="Stacks"
        description="Groups of containers, each described in one file."
        action={
          <>
            <Button render={<Link to="/docker/import-stack" />}>
              <FileInput />
              Import
            </Button>
            <Button variant="default" render={<Link to="/docker/new-stack" />}>
              <Plus />
              New stack
            </Button>
          </>
        }
      >
        {overview.stacks.length === 0 && (
          <EmptyState Icon={SquareStack}>
            There are no stacks yet. Make one, or import a compose file that is on the server.
          </EmptyState>
        )}
        {overview.stacks.length > 0 && (
          <Table>
            <thead>
              <tr>
                <TableHead>Stack</TableHead>
                <TableHead>Status</TableHead>
                <TableHead>
                  <span className="visually-hidden">Actions</span>
                </TableHead>
              </tr>
            </thead>
            <tbody>
              {overview.stacks.map((stack) => (
                <StackRow key={stack.name} stack={stack} overview={overview} />
              ))}
            </tbody>
          </Table>
        )}
      </Section>
    </>
  );
}
