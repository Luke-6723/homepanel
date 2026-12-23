import { Container as ContainerIcon, Play, RotateCw, ScrollText, Square, Trash2 } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { EmptyState } from '../../components/EmptyState';
import { ErrorNotice } from '../../components/ErrorNotice';
import { Time } from '../../components/Time';
import { Badge } from '../../components/ui/badge';
import type { BadgeVariant } from '../../components/ui/badge';
import { ActionMenu, MenuItem } from '../../components/ui/menu';
import { Table, TableCell, TableHead, TableRow, TableRowHead } from '../../components/ui/table';
import { changeContainer, removeContainer } from './api';
import type { Container, ContainerChange } from './api';
import { isActive, needsAttention, statusName, statusSince } from './describe';
import { useAction } from './useAction';

function badgeFor(container: Container): BadgeVariant {
  if (needsAttention(container)) {
    return 'error';
  }
  if (container.status === 'running') {
    return 'success';
  }

  return 'neutral';
}

function Status({ container }: { container: Container }): ReactNode {
  const since = statusSince(container);
  const hasFailed = container.status === 'exited' && container.exit_code !== 0;

  return (
    <>
      <Badge variant={badgeFor(container)}>{statusName(container)}</Badge>
      {since !== null && (
        <span className="mt-1 block text-xs text-muted-foreground">
          Since <Time at={since} />
        </span>
      )}
      {hasFailed && (
        <span className="block text-xs text-muted-foreground">
          Exit code {String(container.exit_code)}
        </span>
      )}
      {container.error !== '' && !isActive(container) && (
        <span className="block wrap-anywhere">{container.error}</span>
      )}
    </>
  );
}

function ContainerRow({ container }: { container: Container }): ReactNode {
  const { name } = container;
  const { error, isBusy, run } = useAction();
  const [isRemoving, setIsRemoving] = useState(false);

  const item = (label: string, icon: ReactNode, change: ContainerChange): ReactNode => (
    <MenuItem
      disabled={isBusy}
      onClick={() => {
        run(() => changeContainer(name, change));
      }}
    >
      {icon}
      {label}
    </MenuItem>
  );

  return (
    <TableRow>
      <TableRowHead>
        {name}
        <span className="block font-normal text-muted-foreground">{container.image}</span>
        {container.stack !== null && (
          <span className="block font-normal text-muted-foreground">Stack {container.stack}</span>
        )}
        {container.ports.length > 0 && (
          <span className="block font-normal text-muted-foreground">
            Ports {container.ports.join(', ')}
          </span>
        )}
        {error !== null && (
          <div className="mt-2 font-normal">
            <ErrorNotice error={error} />
          </div>
        )}
      </TableRowHead>
      <TableCell>
        <Status container={container} />
      </TableCell>
      <TableCell className="text-right">
        <ActionMenu label={`Actions for ${name}`}>
          <MenuItem render={<Link to={`/docker/containers/${name}/log`} />}>
            <ScrollText />
            View log
          </MenuItem>
          {!isActive(container) && item('Start', <Play />, 'start')}
          {isActive(container) && item('Restart', <RotateCw />, 'restart')}
          {isActive(container) && item('Stop', <Square />, 'stop')}
          {!isActive(container) && (
            <MenuItem
              variant="destructive"
              onClick={() => {
                setIsRemoving(true);
              }}
            >
              <Trash2 />
              Remove
            </MenuItem>
          )}
        </ActionMenu>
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
      </TableCell>
    </TableRow>
  );
}

/** Belongs in a `Section`. */
export function ContainerTable({ containers }: { containers: Container[] }): ReactNode {
  if (containers.length === 0) {
    return <EmptyState Icon={ContainerIcon}>There are no containers here yet.</EmptyState>;
  }

  return (
    <Table>
      <thead>
        <tr>
          <TableHead>Container</TableHead>
          <TableHead className="w-44 max-sm:w-32">Status</TableHead>
          <TableHead className="w-16">
            <span className="visually-hidden">Actions</span>
          </TableHead>
        </tr>
      </thead>
      <tbody>
        {containers.map((container) => (
          <ContainerRow key={container.id} container={container} />
        ))}
      </tbody>
    </Table>
  );
}
