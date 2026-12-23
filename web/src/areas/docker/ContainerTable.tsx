import { useState } from 'react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { Time } from '../../components/Time';
import { changeContainer, removeContainer } from './api';
import type { Container, ContainerChange } from './api';
import { isActive, needsAttention, statusName, statusSince } from './describe';
import { useAction } from './useAction';

function Status({ container }: { container: Container }): ReactNode {
  const since = statusSince(container);
  const hasFailed = container.status === 'exited' && container.exit_code !== 0;

  return (
    <>
      {needsAttention(container) && <span className="tag failed">{statusName(container)}</span>}
      {!needsAttention(container) && <span className="tag">{statusName(container)}</span>}
      {since !== null && (
        <span className="secondary line">
          Since <Time at={since} />
        </span>
      )}
      {hasFailed && (
        <span className="secondary line">Exit code {String(container.exit_code)}</span>
      )}
      {container.error !== '' && !isActive(container) && (
        <span className="line">{container.error}</span>
      )}
    </>
  );
}

function ContainerRow({ container }: { container: Container }): ReactNode {
  const { name } = container;
  const { error, isBusy, run } = useAction();
  const [isRemoving, setIsRemoving] = useState(false);

  const button = (label: string, change: ContainerChange): ReactNode => (
    <button
      type="button"
      aria-label={`${label} ${name}`}
      aria-disabled={isBusy}
      onClick={() => {
        run(() => changeContainer(name, change));
      }}
    >
      {label}
    </button>
  );

  return (
    <tr>
      <th scope="row">
        {name}
        <span className="secondary line">{container.image}</span>
        {container.stack !== null && (
          <span className="secondary line">Stack {container.stack}</span>
        )}
        {container.ports.length > 0 && (
          <span className="secondary line">Ports {container.ports.join(', ')}</span>
        )}
      </th>
      <td>
        <Status container={container} />
      </td>
      <td>
        <div className="docker-actions">
          <Link
            className="standalone-link"
            to={`/docker/containers/${name}/log`}
            aria-label={`Log of ${name}`}
          >
            Log
          </Link>
          {!isActive(container) && button('Start', 'start')}
          {isActive(container) && button('Restart', 'restart')}
          {isActive(container) && button('Stop', 'stop')}
          {!isActive(container) && (
            <button
              type="button"
              aria-label={`Remove ${name}`}
              onClick={() => {
                setIsRemoving(true);
              }}
            >
              Remove
            </button>
          )}
        </div>
        {error !== null && <ErrorNotice error={error} />}
        {isRemoving && (
          <ConfirmDialog
            title={`Remove container ${name}?`}
            action="Remove container"
            expected={name}
            onConfirm={(typed) => removeContainer(name, typed)}
            onClose={() => {
              setIsRemoving(false);
            }}
          >
            <p>
              Files that the container keeps outside its volumes will be lost, and so will its log.
              Its volumes stay.
            </p>
          </ConfirmDialog>
        )}
      </td>
    </tr>
  );
}

export function ContainerTable({ containers }: { containers: Container[] }): ReactNode {
  if (containers.length === 0) {
    return <p>There are no containers here yet.</p>;
  }

  return (
    <table className="docker-table">
      <thead>
        <tr>
          <th scope="col">Container</th>
          <th scope="col">Status</th>
          <th scope="col">Actions</th>
        </tr>
      </thead>
      <tbody>
        {containers.map((container) => (
          <ContainerRow key={container.id} container={container} />
        ))}
      </tbody>
    </table>
  );
}
