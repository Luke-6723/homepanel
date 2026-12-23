import { useState } from 'react';
import type { ReactNode } from 'react';
import { Link, useParams } from 'react-router';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { PageTitle } from '../../components/PageTitle';
import { forgetStack, runStack } from './api';
import type { Overview, Stack, StackAction } from './api';
import { ContainerTable } from './ContainerTable';
import { runningCount } from './describe';
import { JobPanel } from './JobPanel';
import { RemoveStackDialog } from './RemoveStackDialog';
import { StackFilesSection } from './StackFilesSection';
import { useAction } from './useAction';

function RunButtons({ stack, isWorking }: { stack: string; isWorking: boolean }): ReactNode {
  const { error, isBusy, run } = useAction();
  const isBlocked = isBusy || isWorking;

  const start = (action: StackAction) => (): void => {
    if (!isBlocked) {
      run(() => runStack(stack, action));
    }
  };

  return (
    <>
      {error !== null && <ErrorNotice error={error} />}
      <div className="row">
        <button
          type="button"
          className="primary"
          aria-disabled={isBlocked}
          onClick={start('start')}
        >
          Start
        </button>
        <button type="button" aria-disabled={isBlocked} onClick={start('update')}>
          Update
        </button>
        <button type="button" aria-disabled={isBlocked} onClick={start('stop')}>
          Stop
        </button>
      </div>
      <p className="secondary">
        Start also applies changes to the files. Update gets newer images first.
      </p>
    </>
  );
}

function RemoveSection({ stack }: { stack: Stack }): ReactNode {
  const [dialog, setDialog] = useState<'remove' | 'forget' | null>(null);
  const close = (): void => {
    setDialog(null);
  };

  return (
    <section className="docker-section">
      <h2>Remove</h2>
      <div className="row">
        <button
          type="button"
          onClick={() => {
            setDialog('remove');
          }}
        >
          Remove stack
        </button>
        <button
          type="button"
          onClick={() => {
            setDialog('forget');
          }}
        >
          Stop managing it
        </button>
      </div>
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
    </section>
  );
}

export function StackPage({ overview }: { overview: Overview }): ReactNode {
  const { name = '' } = useParams();
  const stack = overview.stacks.find((known) => known.name === name && known.is_managed);
  const containers = overview.containers.filter((container) => container.stack === name);
  const job = overview.jobs.findLast((known) => known.stack === name);
  const back = (
    <Link className="standalone-link" to="/docker">
      Back to Docker
    </Link>
  );

  if (stack === undefined) {
    return (
      <>
        <PageTitle area="Docker">homepanel does not manage {name}</PageTitle>
        {back}
        {job !== undefined && <JobPanel key={job.id} job={job} />}
      </>
    );
  }

  return (
    <>
      <PageTitle area="Docker">
        {name}: {runningCount(containers).toLowerCase()}
      </PageTitle>
      {back}
      <p className="secondary docker-path">{stack.path}</p>
      {stack.file_error !== null && <p className="notice">{stack.file_error}</p>}
      <RunButtons stack={name} isWorking={job?.status === 'running'} />
      {job !== undefined && <JobPanel key={job.id} job={job} />}
      <section className="docker-section">
        <h2>Containers</h2>
        <ContainerTable containers={containers} />
      </section>
      <StackFilesSection key={name} stack={name} />
      <RemoveSection stack={stack} />
    </>
  );
}
