import { useId, useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Time } from '../../components/Time';
import { formatBytes } from '../../lib/format';
import { InstallSoftware } from '../updates/InstallSoftware';
import { acknowledge, checkDisks } from './api';
import type { Disk, Overview, Reading } from './api';
import { diskTitle, healthState } from './describe';
import type { HealthState } from './describe';
import { PrepareDialog } from './PrepareDialog';
import { useAction } from './useAction';

const healthTags: Record<HealthState, { name: string; className: string }> = {
  failing: { name: 'Failing', className: 'tag failed' },
  bad_sectors: { name: 'Bad sectors', className: 'tag warning' },
  silent: { name: 'Did not answer', className: 'tag warning' },
  healthy: { name: 'Healthy', className: 'tag' },
  unsupported: { name: 'No health report', className: 'tag' },
  unread: { name: 'Not read yet', className: 'tag' },
};

function formatCount(count: number | null): string {
  if (count === null) {
    return 'not reported';
  }

  return count.toLocaleString();
}

function Readings({ reading }: { reading: Reading }): ReactNode {
  return (
    <dl className="storage-readings">
      <div>
        <dt>Temperature</dt>
        <dd>
          {reading.celsius === null && 'not reported'}
          {reading.celsius !== null && `${String(reading.celsius)} °C`}
        </dd>
      </div>
      <div>
        <dt>Hours on</dt>
        <dd>{formatCount(reading.power_on_hours)}</dd>
      </div>
      <div>
        <dt>Reallocated sectors</dt>
        <dd>{formatCount(reading.reallocated_sectors)}</dd>
      </div>
      <div>
        <dt>Pending sectors</dt>
        <dd>{formatCount(reading.pending_sectors)}</dd>
      </div>
    </dl>
  );
}

function SectorReminder({ disk, onChanged }: { disk: Disk; onChanged: () => void }): ReactNode {
  const action = useAction(onChanged);
  const noteId = useId();
  const { reading, are_sectors_acknowledged: isAcknowledged } = disk.health;
  if (reading === null || healthState(disk) !== 'bad_sectors') {
    return null;
  }

  const toggle = (): void => {
    action.run(() =>
      acknowledge({
        fact: 'bad_sectors',
        disk: disk.name,
        is_acknowledged: !isAcknowledged,
      }),
    );
  };

  return (
    <>
      <p id={noteId} className="secondary">
        {isAcknowledged && 'You will be told again only if the number grows.'}
        {!isAcknowledged && 'A growing number means that the disk is wearing out.'}
      </p>
      <button
        type="button"
        className="fit"
        aria-disabled={action.isBusy}
        aria-describedby={noteId}
        onClick={toggle}
      >
        {isAcknowledged && 'Remind me of bad sectors again'}
        {!isAcknowledged && 'Stop reminding me of bad sectors'}
      </button>
      {action.error !== null && <ErrorNotice error={action.error} />}
    </>
  );
}

function HealthCell({ disk, onChanged }: { disk: Disk; onChanged: () => void }): ReactNode {
  const tag = healthTags[healthState(disk)];
  const { reading, is_asleep: isAsleep, failed_reads: failedReads } = disk.health;
  const isOld = isAsleep || failedReads > 0;

  return (
    <div className="storage-column">
      <div className="storage-tags">
        <span className={tag.className}>{tag.name}</span>
        {isAsleep && <span className="tag">Asleep</span>}
      </div>
      {reading !== null && reading.verdict !== 'unsupported' && <Readings reading={reading} />}
      {reading === null && isAsleep && (
        <p className="secondary">It will be read when something else wakes it.</p>
      )}
      {reading !== null && (
        <p className="secondary">
          {isOld && 'Last read '}
          {!isOld && 'Read '}
          <Time at={reading.at} />
        </p>
      )}
      <SectorReminder disk={disk} onChanged={onChanged} />
    </div>
  );
}

export function describeContent(content: Disk['contents'][number]): string {
  const parts = [formatBytes(content.size), content.filesystem ?? 'unknown content'];
  if (content.label !== null) {
    parts.push(`named ${content.label}`);
  }
  if (content.mount_point !== null) {
    parts.push(`mounted at ${content.mount_point}`);
  }

  return parts.join(', ');
}

export function Contents({ disk }: { disk: Disk }): ReactNode {
  if (disk.contents.length === 0) {
    return <p>Nothing that homepanel recognises.</p>;
  }

  return (
    <ul className="storage-list">
      {disk.contents.map((content) => (
        <li key={content.name}>
          <strong>{content.name}</strong> {describeContent(content)}
        </li>
      ))}
    </ul>
  );
}

interface DiskRowProps {
  disk: Disk;
  onPrepare: (disk: Disk) => void;
  onChanged: () => void;
}

function DiskRow({ disk, onPrepare, onChanged }: DiskRowProps): ReactNode {
  return (
    <tr>
      <th scope="row">
        {disk.name}
        <span className="secondary line">{diskTitle(disk)}</span>
        <span className="secondary line">{formatBytes(disk.size)}</span>
        <span className="secondary line">Serial {disk.serial ?? 'not reported'}</span>
      </th>
      <td>
        <HealthCell disk={disk} onChanged={onChanged} />
      </td>
      <td>
        <div className="storage-column">
          <Contents disk={disk} />
          {disk.refusal !== null && (
            <p className="secondary">Cannot be erased. {disk.refusal}</p>
          )}
          {disk.refusal === null && (
            <button
              type="button"
              className="fit"
              aria-label={`Prepare ${disk.name}`}
              onClick={() => {
                onPrepare(disk);
              }}
            >
              Prepare
            </button>
          )}
        </div>
      </td>
    </tr>
  );
}

export function DiskTable({
  overview,
  onChanged,
}: {
  overview: Overview;
  onChanged: () => void;
}): ReactNode {
  const [chosen, setChosen] = useState<Disk | null>(null);
  const check = useAction(onChanged);

  return (
    <section className="storage-column" aria-labelledby="disks">
      <div className="row">
        <h2 id="disks">Disks</h2>
        {overview.can_read_health && (
          <button
            type="button"
            aria-disabled={check.isBusy}
            onClick={() => {
              check.run(checkDisks);
            }}
          >
            {check.isBusy && 'Checking'}
            {!check.isBusy && 'Check now'}
          </button>
        )}
      </div>
      {check.error !== null && <ErrorNotice error={check.error} />}
      {!overview.can_read_health && (
        <>
          <p>Disk health cannot be read yet.</p>
          <InstallSoftware software="smartmontools" onInstalled={onChanged} />
        </>
      )}
      {overview.disks.length === 0 && <p>This server has no disks that homepanel can see.</p>}
      {overview.disks.length > 0 && (
        <table className="storage-disks">
          <caption className="visually-hidden">Disks with their health and what is on them</caption>
          <thead>
            <tr>
              <th scope="col">Disk</th>
              <th scope="col">Health</th>
              <th scope="col">On it</th>
            </tr>
          </thead>
          <tbody>
            {overview.disks.map((disk) => (
              <DiskRow key={disk.name} disk={disk} onPrepare={setChosen} onChanged={onChanged} />
            ))}
          </tbody>
        </table>
      )}
      {chosen !== null && (
        <PrepareDialog
          disk={chosen}
          overview={overview}
          onStarted={onChanged}
          onClose={() => {
            setChosen(null);
          }}
        />
      )}
    </section>
  );
}
