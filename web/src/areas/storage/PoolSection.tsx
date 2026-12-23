import { useId, useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { formatBytes } from '../../lib/format';
import { acknowledge, addMember, removeMember } from './api';
import type { Filesystem, Member, Pool } from './api';
import { FindForm } from './FindForm';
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
    return <p>Every member is on a RAID that survives the loss of a disk.</p>;
  }
  if (pool.is_degraded) {
    return (
      <p>
        <span className="tag failed">RAID not complete</span> A RAID below this pool lacks a disk or
        is still copying to a new one. If another disk fails, files may be lost.
      </p>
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
    <div className="storage-column">
      <p>
        <span className="tag warning">No redundancy</span> If a disk in this pool fails, the files on
        it are lost. The pool joins disks, but keeps no second copy.
      </p>
      <button type="button" className="fit" aria-disabled={action.isBusy} onClick={toggle}>
        {isAcknowledged && 'List it as a problem again'}
        {!isAcknowledged && 'I know, stop listing it as a problem'}
      </button>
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
    <tr>
      <th scope="row">
        {member.path}
        {member.disk !== null && <span className="secondary line">On {member.disk}</span>}
      </th>
      <td>
        {member.is_mounted && <SpaceUse space={member.space} />}
        {!member.is_mounted && <span className="tag failed">Not mounted</span>}
      </td>
      {isRemovable && (
        <td className="action">
          <button
            type="button"
            aria-label={`Remove ${member.path}`}
            onClick={() => {
              onRemove(member);
            }}
          >
            Remove
          </button>
        </td>
      )}
    </tr>
  );
}

function Members({ pool, onChanged }: { pool: Pool; onChanged: () => void }): ReactNode {
  const [leaving, setLeaving] = useState<Member | null>(null);
  const isRemovable = pool.read_only_reason === null && pool.members.length > 1;

  return (
    <>
      <table>
        <caption className="visually-hidden">Members of {pool.mount_point}</caption>
        <thead>
          <tr>
            <th scope="col">Member</th>
            <th scope="col">Use</th>
            {isRemovable && (
              <th scope="col">
                <span className="visually-hidden">Action</span>
              </th>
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
      </table>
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

function AddMemberForm({ pool, candidates, onChanged }: PoolSectionProps): ReactNode {
  const [path, setPath] = useState('');
  const action = useAction(onChanged);
  const chosen = candidates.find((candidate) => candidate.mount_point === path) ?? candidates[0];
  if (chosen === undefined) {
    return (
      <div className="panel">
        <h3 className="storage-heading">Add a disk</h3>
        <p className="secondary">
          No mounted disk is free to join. Prepare an unused disk under Disks to add it.
        </p>
      </div>
    );
  }

  const add = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    action.run(() => addMember(pool.mount_point, chosen.mount_point));
  };

  return (
    <form className="panel" onSubmit={add}>
      <h3 className="storage-heading">Add a disk</h3>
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
      <p className="secondary">
        Files already on it show up in the pool. Nothing is erased. New files go to it as well.
      </p>
      {action.error !== null && <ErrorNotice error={action.error} />}
      <button type="submit" className="fit" aria-disabled={action.isBusy}>
        Add to pool
      </button>
    </form>
  );
}

export function PoolSection(props: PoolSectionProps): ReactNode {
  const { pool, onChanged } = props;
  const headingId = useId();
  const isChangeable = pool.read_only_reason === null;

  return (
    <section className="storage-column" aria-labelledby={headingId}>
      <h2 id={headingId}>Pool {pool.mount_point}</h2>
      {pool.is_mounted && <SpaceUse space={pool.space} />}
      {pool.read_only_reason !== null && <p>{pool.read_only_reason}</p>}
      <Redundancy pool={pool} onChanged={onChanged} />
      <Members pool={pool} onChanged={onChanged} />
      <div className="forms">
        {isChangeable && <PoolSettings pool={pool} onChanged={onChanged} />}
        {isChangeable && <AddMemberForm {...props} />}
        {pool.is_mounted && <FindForm pool={pool} />}
      </div>
    </section>
  );
}
