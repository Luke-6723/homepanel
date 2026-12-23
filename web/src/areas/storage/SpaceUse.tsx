import type { ReactNode } from 'react';

import { UsageBar } from '../../components/UsageBar';
import { formatBytes } from '../../lib/format';
import type { Space } from './api';
import { usedShare } from './describe';

const NEARLY_FULL = 0.9;

export function SpaceUse({ space }: { space: Space | null }): ReactNode {
  if (space === null) {
    return <span className="text-muted-foreground">Unknown</span>;
  }
  const share = usedShare(space);

  return (
    <div className="flex flex-col gap-1.5">
      <UsageBar share={share} isHigh={share >= NEARLY_FULL} />
      <p className="flex flex-wrap justify-between gap-x-3 text-sm tabular-nums">
        <span>{Math.round(share * 100)}% used</span>
        <span className="text-muted-foreground">
          {formatBytes(space.available)} free of {formatBytes(space.size)}
        </span>
      </p>
    </div>
  );
}
