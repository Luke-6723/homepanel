import { CircleArrowUp, Play, Square, Trash2, Unlink } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';
import { useParams } from 'react-router';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { Notice } from '../../components/Notice';
import { PageTitle } from '../../components/PageTitle';
import { Section } from '../../components/Section';
import { Button } from '../../components/ui/button';
import { ActionMenu, MenuItem } from '../../components/ui/menu';
import { forgetStack, runStack } from './api';
import type { Container, JobSummary, Overview, Stack, StackAction } from './api';
import { ContainerTable } from './ContainerTable';
import { runningCount } from './describe';
import { JobPanel } from './JobPanel';
import { RemoveStackDialog } from './RemoveStackDialog';
import { StackFilesSection } from './StackFilesSection';
import { useAction } from './useAction';

function MoreActions({ stack }: { stack: Stack }): ReactNode {
  const [dialog, setDialog] = useState<'remove' | 'forget' | null>(null);
  const close = (): void => {
    setDialog(null);
  };

  return (
    <>
      <ActionMenu label={`More actions for ${stack.name}`}>
        <MenuItem
          onClick={() => {
            setDialog('forget');
          }}
        >
          <Unlink />
          Stop managing it
        </MenuItem>
        <MenuItem
          variant="destructive"
          onClick={() => {
            setDialog('remove');
          }}
        >
          <Trash2 />
          Remove stack
        </MenuItem>
      </ActionMenu>
      {dialog === 'remove' && (
        <RemoveStackDialog stack={stack.name} path={stack.path} onClose={close} />
      )}
      {dialog === 'forget' && (
        <ConfirmDialog
          title={`Stop managing ${stack.name}?`}
          action="Stop managing it"
          onConfirm={() => forgetStack(stack.name)}
          onClose={close}
        >
          <p>
            Its containers keep running and its files stay. You can import {stack.path} again later.
          </p>
        </ConfirmDialog>
      )}
    </>
  );
}

interface ManagedStackProps {
  stack: Stack;
  containers: Container[];
  job: JobSummary | undefined;
}

function ManagedStack({ stack, containers, job }: ManagedStackProps): ReactNode {
  const { name } = stack;
  const { error, isBusy, run } = useAction();
  const isBlocked = isBusy || job?.status === 'running';

  const start = (action: StackAction) => (): void => {
    if (!isBlocked) {
      run(() => runStack(name, action));
    }
  };

  return (
    <>
      <PageTitle
        area="Docker"
        title={name}
        back="/docker"
        action={
          <div className="flex flex-wrap items-center gap-2">
            <Button aria-disabled={isBlocked} onClick={start('stop')}>
              <Square />
              Stop
            </Button>
            <Button aria-disabled={isBlocked} onClick={start('update')}>
              <CircleArrowUp />
              Update
            </Button>
            <Button variant="default" aria-disabled={isBlocked} onClick={start('start')}>
              <Play />
              Start
            </Button>
            <MoreActions stack={stack} />
          </div>
        }
      >
        {runningCount(containers)}
      </PageTitle>
      {error !== null && <ErrorNotice error={error} />}
      {stack.file_error !== null && (
        <Notice variant="error">
          <p>{stack.file_error}</p>
        </Notice>
      )}
      {job !== undefined && <JobPanel key={job.id} job={job} />}
      <Section
        title="Containers"
        description="Start also applies changes to the files. Update gets newer images first."
      >
        <ContainerTable containers={containers} />
      </Section>
      <StackFilesSection key={name} stack={name} path={stack.path} />
    </>
  );
}

export function StackPage({ overview }: { overview: Overview }): ReactNode {
  const { name = '' } = useParams();
  const stack = overview.stacks.find((known) => known.name === name && known.is_managed);
  const containers = overview.containers.filter((container) => container.stack === name);
  const job = overview.jobs.findLast((known) => known.stack === name);

  if (stack === undefined) {
    return (
      <>
        <PageTitle area="Docker" title={name} back="/docker">
          homepanel does not manage this stack
        </PageTitle>
        {job !== undefined && <JobPanel key={job.id} job={job} />}
      </>
    );
  }

  return <ManagedStack key={name} stack={stack} containers={containers} job={job} />;
}
