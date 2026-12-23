import { useState } from 'react';
import type { ReactNode } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { formatBytes } from '../../lib/format';
import { prepareDisk } from './api';
import type { Disk, Overview } from './api';
import { diskTitle, suggestName } from './describe';
import { Contents } from './DiskTable';

interface PrepareDialogProps {
  disk: Disk;
  overview: Overview;
  onStarted: () => void;
  onClose: () => void;
}

const NO_POOL = '';

export function PrepareDialog(props: PrepareDialogProps): ReactNode {
  const { disk, overview, onStarted, onClose } = props;
  const pools = overview.pools.filter((pool) => pool.read_only_reason === null);
  const [name, setName] = useState(() => suggestName(overview));
  const [pool, setPool] = useState(pools[0]?.mount_point ?? NO_POOL);

  const start = async (typed: string): Promise<void> => {
    let chosenPool: string | null = pool;
    if (pool === NO_POOL) {
      chosenPool = null;
    }
    await prepareDisk({ disk: disk.name, typed_serial: typed, name, pool: chosenPool });
    onStarted();
  };

  return (
    <ConfirmDialog
      title={`Erase ${disk.name} and prepare it?`}
      action="Erase disk"
      expected={disk.serial ?? ''}
      onConfirm={start}
      onClose={onClose}
    >
      <p>
        Everything on this {formatBytes(disk.size)} disk ({diskTitle(disk)}) will be lost. On it now:
      </p>
      <Contents disk={disk} />
      <p>It then gets one ext4 filesystem and is mounted at every start.</p>
      <label>
        Name
        <input
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          required
          maxLength={16}
          pattern="[A-Za-z0-9][A-Za-z0-9_\-]*"
          title="Letters, digits, - and _, starting with a letter or digit"
          value={name}
          onChange={(event) => {
            setName(event.target.value);
          }}
        />
      </label>
      <label>
        Add to pool
        <select
          value={pool}
          onChange={(event) => {
            setPool(event.target.value);
          }}
        >
          {pools.map((choice) => (
            <option key={choice.mount_point}>{choice.mount_point}</option>
          ))}
          <option value={NO_POOL}>No pool</option>
        </select>
      </label>
    </ConfirmDialog>
  );
}
