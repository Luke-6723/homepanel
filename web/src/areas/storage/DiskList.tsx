import { HardDrive, Lock, RefreshCw } from 'lucide-react';
import { useId, useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Time } from '../../components/Time';
import { Badge } from '../../components/ui/badge';
import { Button } from '../../components/ui/button';
import { Card } from '../../components/ui/card';
import { formatBytes } from '../../lib/format';
import { InstallSoftware } from '../updates/InstallSoftware';
import { acknowledge, checkDisks } from './api';
import type { Disk, Overview, Reading as HealthReading } from './api';
import { diskTitle, healthState } from './describe';
import { HealthBadge } from './HealthBadge';
import { PrepareDialog } from './PrepareDialog';
import { useAction } from './useAction';

function formatCount(count: number | null): string {
  if (count === null) {
    return 'not reported';
  }

  return count.toLocaleString();
}

function Reading({ name, value }: { name: string; value: string }): ReactNode {
  return (
    <div>
      <dt className="text-xs text-muted-foreground">{name}</dt>
      <dd className="font-medium tabular-nums">{value}</dd>
    </div>
  );
}

function formatTemperature(celsius: number | null): string {
  if (celsius === null) {
    return 'not reported';
  }

  return `${String(celsius)} °C`;
}

function Readings({ reading }: { reading: HealthReading }): ReactNode {
  return (
    <dl className="grid grid-cols-2 gap-x-4 gap-y-3 rounded-xl bg-muted p-3.5 text-sm sm:grid-cols-4">
      <Reading name="Temperature" value={formatTemperature(reading.celsius)} />
      <Reading name="Hours on" value={formatCount(reading.power_on_hours)} />
      <Reading name="Reallocated" value={formatCount(reading.reallocated_sectors)} />
      <Reading name="Pending" value={formatCount(reading.pending_sectors)} />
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
      <p id={noteId} className="text-sm text-muted-foreground">
        {isAcknowledged && 'You will be told again only if the number grows.'}
        {!isAcknowledged && 'A growing number means that the disk is wearing out.'}
      </p>
      <Button
        size="sm"
        className="self-start"
        aria-disabled={action.isBusy}
        aria-describedby={noteId}
        onClick={toggle}
      >
        {isAcknowledged && 'Remind me of bad sectors again'}
        {!isAcknowledged && 'Stop reminding me of bad sectors'}
      </Button>
      {action.error !== null && <ErrorNotice error={action.error} />}
    </>
  );
}

function ReadTime({ disk }: { disk: Disk }): ReactNode {
  const { reading, is_asleep: isAsleep, failed_reads: failedReads } = disk.health;
  const isOld = isAsleep || failedReads > 0;
  if (reading === null) {
    return isAsleep && <p>It will be read when something else wakes it.</p>;
  }

  return (
    <p>
      {isOld && 'Last read '}
      {!isOld && 'Read '}
      <Time at={reading.at} />
    </p>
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
    <ul className="flex flex-col gap-1 text-sm wrap-anywhere">
      {disk.contents.map((content) => (
        <li key={content.name}>
          <strong>{content.name}</strong> {describeContent(content)}
        </li>
      ))}
    </ul>
  );
}

interface DiskCardProps {
  disk: Disk;
  onPrepare: (disk: Disk) => void;
  onChanged: () => void;
}

function DiskCard({ disk, onPrepare, onChanged }: DiskCardProps): ReactNode {
  const headingId = useId();
  const { reading, is_asleep: isAsleep } = disk.health;

  return (
    <Card aria-labelledby={headingId} className="gap-4 p-5">
      <div className="flex flex-wrap items-start gap-3">
        <span className="grid size-9 shrink-0 place-content-center rounded-lg bg-muted text-muted-foreground">
          <HardDrive className="size-4.5" />
        </span>
        <div className="flex-[1_1_140px] wrap-anywhere">
          <h2 id={headingId} data-slot="card-title" className="text-[15px] font-semibold">
            {disk.name}
          </h2>
          <p className="text-sm text-muted-foreground">
            {diskTitle(disk)}, {formatBytes(disk.size)}
          </p>
        </div>
        <div className="flex flex-wrap gap-1.5">
          {isAsleep && <Badge>Asleep</Badge>}
          <HealthBadge disk={disk} />
        </div>
      </div>
      {reading !== null && reading.verdict !== 'unsupported' && <Readings reading={reading} />}
      <SectorReminder disk={disk} onChanged={onChanged} />
      <Contents disk={disk} />
      <div className="mt-auto flex flex-wrap items-end justify-between gap-3 border-t pt-3.5 text-xs text-muted-foreground">
        <div className="flex-[1_1_200px]">
          <p>Serial {disk.serial ?? 'not reported'}</p>
          <ReadTime disk={disk} />
          {disk.refusal !== null && (
            <p>
              <Lock className="mr-1 inline size-3 align-[-1px]" />
              Cannot be erased. {disk.refusal}
            </p>
          )}
        </div>
        {disk.refusal === null && (
          <Button
            size="sm"
            aria-label={`Prepare ${disk.name}`}
            onClick={() => {
              onPrepare(disk);
            }}
          >
            Prepare
          </Button>
        )}
      </div>
    </Card>
  );
}

interface DiskListProps {
  overview: Overview;
  onChanged: () => void;
}

export function DiskList({ overview, onChanged }: DiskListProps): ReactNode {
  const [chosen, setChosen] = useState<Disk | null>(null);

  return (
    <>
      {!overview.can_read_health && (
        <>
          <p>Disk health cannot be read yet.</p>
          <InstallSoftware software="smartmontools" onInstalled={onChanged} />
        </>
      )}
      {overview.disks.length === 0 && <p>This server has no disks that homepanel can see.</p>}
      <div className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,440px),1fr))] gap-4">
        {overview.disks.map((disk) => (
          <DiskCard key={disk.name} disk={disk} onPrepare={setChosen} onChanged={onChanged} />
        ))}
      </div>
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
    </>
  );
}

/** Reads the health of every disk that is awake. */
export function CheckButton({ onChanged }: { onChanged: () => void }): ReactNode {
  const check = useAction(onChanged);

  return (
    <div className="flex flex-wrap items-center gap-3">
      {check.error !== null && <ErrorNotice error={check.error} />}
      <Button
        aria-disabled={check.isBusy}
        onClick={() => {
          check.run(checkDisks);
        }}
      >
        <RefreshCw />
        {check.isBusy && 'Checking'}
        {!check.isBusy && 'Check now'}
      </Button>
    </div>
  );
}
