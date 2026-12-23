import { FileSearch, Plus, Settings2, TriangleAlert, Unplug } from 'lucide-react';
import { useId, useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { Badge } from '../../components/ui/badge';
import { Button } from '../../components/ui/button';
import { Card, CardHeader, CardPanel, CardTitle } from '../../components/ui/card';
import { Dialog, DialogFooter, DialogPanel } from '../../components/ui/dialog';
import { ActionMenu, MenuItem } from '../../components/ui/menu';
import {
  Table,
  TableCell,
  TableHead,
  TableRow,
  TableRowHead,
} from '../../components/ui/table';
import { formatBytes } from '../../lib/format';
import { acknowledge, addMember, removeMember } from './api';
import type { Filesystem, Member, Pool } from './api';
import { BYTES_PER_GIB, policyName } from './describe';
import { FindDialog } from './FindForm';
import { PoolSettings } from './PoolSettings';
import { SpaceUse } from './SpaceUse';
import { useAction } from './useAction';

interface PoolSectionProps {
  pool: Pool;
  /** Filesystems that could join it. */
  candidates: Filesystem[];
  onChanged: () => void;
}

function Redundancy({ pool, onChanged }: { pool: Pool; onChanged: () => void }): ReactNode {
  const action = useAction(onChanged);
  if (pool.has_redundancy) {
    return (
      <p className="text-sm text-muted-foreground">
        Every member is on a RAID that survives the loss of a disk.
      </p>
    );
  }
  if (pool.is_degraded) {
    return (
      <div className="flex flex-col items-start gap-1.5 text-sm">
        <Badge variant="error">RAID not complete</Badge>
        <p>
          A RAID below this pool lacks a disk or is still copying to a new one. If another disk
          fails, files may be lost.
        </p>
      </div>
    );
  }
  const isAcknowledged = pool.is_missing_redundancy_acknowledged;

  const toggle = (): void => {
    action.run(() =>
      acknowledge({
        fact: 'no_redundancy',
        pool: pool.mount_point,
        is_acknowledged: !isAcknowledged,
      }),
    );
  };

  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-3 rounded-xl border border-warning/25 bg-warning/8 px-4 py-3 text-sm">
      <TriangleAlert className="size-4.5 shrink-0 text-warning-foreground" />
      <div className="flex-[1_1_260px]">
        <p className="font-semibold">No redundancy</p>
        <p className="text-muted-foreground">
          If a disk in this pool fails, the files on it are lost. The pool joins disks, but keeps no
          second copy.
        </p>
      </div>
      <Button size="sm" aria-disabled={action.isBusy} onClick={toggle}>
        {isAcknowledged && 'List it as a problem again'}
        {!isAcknowledged && 'Stop listing it as a problem'}
      </Button>
      {action.error !== null && <ErrorNotice error={action.error} />}
    </div>
  );
}

interface MemberRowProps {
  member: Member;
  isRemovable: boolean;
  onRemove: (member: Member) => void;
}

function MemberRow({ member, isRemovable, onRemove }: MemberRowProps): ReactNode {
  return (
    <TableRow>
      <TableRowHead>
        {member.path}
        {member.disk !== null && (
          <span className="block font-normal text-muted-foreground">On {member.disk}</span>
        )}
      </TableRowHead>
      <TableCell>
        {member.is_mounted && <SpaceUse space={member.space} />}
        {!member.is_mounted && <Badge variant="error">Not mounted</Badge>}
      </TableCell>
      {isRemovable && (
        <TableCell className="text-right">
          <ActionMenu label={`Actions for ${member.path}`}>
            <MenuItem
              variant="destructive"
              onClick={() => {
                onRemove(member);
              }}
            >
              <Unplug />
              Remove from pool
            </MenuItem>
          </ActionMenu>
        </TableCell>
      )}
    </TableRow>
  );
}

function Members({ pool, onChanged }: { pool: Pool; onChanged: () => void }): ReactNode {
  const [leaving, setLeaving] = useState<Member | null>(null);
  const isRemovable = pool.read_only_reason === null && pool.members.length > 1;

  return (
    <>
      <Table>
        <caption className="visually-hidden">Members of {pool.mount_point}</caption>
        <thead>
          <tr>
            <TableHead>Member</TableHead>
            <TableHead className="w-1/2">Use</TableHead>
            {isRemovable && (
              <TableHead className="w-16">
                <span className="visually-hidden">Actions</span>
              </TableHead>
            )}
          </tr>
        </thead>
        <tbody>
          {pool.members.map((member) => (
            <MemberRow
              key={member.path}
              member={member}
              isRemovable={isRemovable}
              onRemove={setLeaving}
            />
          ))}
        </tbody>
      </Table>
      {leaving !== null && (
        <ConfirmDialog
          title={`Remove ${leaving.path} from the pool?`}
          action="Remove from pool"
          onConfirm={async () => {
            await removeMember(pool.mount_point, leaving.path);
            onChanged();
          }}
          onClose={() => {
            setLeaving(null);
          }}
        >
          <p>
            Its files leave {pool.mount_point}, so shares and programs that use the pool no longer
            see them. Nothing is deleted: the files stay on the disk, at {leaving.path}.
          </p>
          {leaving.space !== null && <p>{formatBytes(leaving.space.used)} is in use on it.</p>}
        </ConfirmDialog>
      )}
    </>
  );
}

interface AddDiskDialogProps extends PoolSectionProps {
  onClose: () => void;
}

function AddDiskDialog({ pool, candidates, onChanged, onClose }: AddDiskDialogProps): ReactNode {
  const [path, setPath] = useState('');
  const action = useAction(() => {
    onChanged();
    onClose();
  });
  const chosen = candidates.find((candidate) => candidate.mount_point === path) ?? candidates[0];
  if (chosen === undefined) {
    return (
      <Dialog title="Add a disk" onClose={onClose}>
        <DialogPanel>
          <p>No mounted disk is free to join. Prepare an unused disk under Disks to add it.</p>
        </DialogPanel>
      </Dialog>
    );
  }

  const add = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    action.run(() => addMember(pool.mount_point, chosen.mount_point));
  };

  return (
    <Dialog title="Add a disk" onClose={onClose}>
      <form className="flex min-h-0 flex-col" onSubmit={add}>
        <DialogPanel>
          <label>
            Mounted disk
            <select
              value={chosen.mount_point}
              onChange={(event) => {
                setPath(event.target.value);
              }}
            >
              {candidates.map((candidate) => (
                <option key={candidate.mount_point}>{candidate.mount_point}</option>
              ))}
            </select>
          </label>
          <p className="text-sm text-muted-foreground">
            Files already on it show up in the pool. Nothing is erased. New files go to it as well.
          </p>
          {action.error !== null && <ErrorNotice error={action.error} />}
        </DialogPanel>
        <DialogFooter>
          <Button type="submit" variant="default" aria-disabled={action.isBusy}>
            Add to pool
          </Button>
        </DialogFooter>
      </form>
    </Dialog>
  );
}

type OpenDialog = 'add' | 'find' | 'settings' | null;

export function PoolSection(props: PoolSectionProps): ReactNode {
  const { pool, onChanged } = props;
  const headingId = useId();
  const [openDialog, setOpenDialog] = useState<OpenDialog>(null);
  const isChangeable = pool.read_only_reason === null;
  const minimumFree = Number((pool.minimum_free_bytes / BYTES_PER_GIB).toFixed(2));

  const close = (): void => {
    setOpenDialog(null);
  };

  return (
    <Card aria-labelledby={headingId}>
      <CardHeader>
        <CardTitle id={headingId}>{pool.mount_point}</CardTitle>
        <div className="flex flex-wrap gap-2">
          {pool.is_mounted && (
            <Button
              onClick={() => {
                setOpenDialog('find');
              }}
            >
              <FileSearch />
              Find a file
            </Button>
          )}
          {isChangeable && (
            <>
              <Button
                onClick={() => {
                  setOpenDialog('settings');
                }}
              >
                <Settings2 />
                Settings
              </Button>
              <Button
                variant="default"
                onClick={() => {
                  setOpenDialog('add');
                }}
              >
                <Plus />
                Add disk
              </Button>
            </>
          )}
        </div>
      </CardHeader>
      <CardPanel className="flex flex-col gap-4">
        {pool.is_mounted && <SpaceUse space={pool.space} />}
        {pool.read_only_reason !== null && <p className="text-sm">{pool.read_only_reason}</p>}
        <Redundancy pool={pool} onChanged={onChanged} />
        <dl className="grid gap-x-8 gap-y-3 text-sm sm:grid-cols-2">
          <div>
            <dt className="text-xs text-muted-foreground">New files go to</dt>
            <dd className="font-medium">{policyName(pool.create_policy)}</dd>
          </div>
          <div>
            <dt className="text-xs text-muted-foreground">A disk gets no new files below</dt>
            <dd className="font-medium">{minimumFree} GiB free</dd>
          </div>
        </dl>
      </CardPanel>
      <Members pool={pool} onChanged={onChanged} />
      {openDialog === 'add' && <AddDiskDialog {...props} onClose={close} />}
      {openDialog === 'find' && <FindDialog pool={pool} onClose={close} />}
      {openDialog === 'settings' && (
        <PoolSettings pool={pool} onChanged={onChanged} onClose={close} />
      )}
    </Card>
  );
}
