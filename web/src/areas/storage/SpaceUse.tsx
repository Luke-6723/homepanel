import type { ReactNode } from 'react';

import { UsageBar } from '../../components/UsageBar';
import { formatBytes } from '../../lib/format';
import type { Space } from './api';
import { usedShare } from './describe';

export function SpaceUse({ space }: { space: Space | null }): ReactNode {
  if (space === null) {
    return <span className="secondary">Unknown</span>;
  }
  const share = usedShare(space);

  return (
    <div className="storage-use">
      <UsageBar share={share} />
      <span>
        {Math.round(share * 100)}% used, {formatBytes(space.available)} free of{' '}
        {formatBytes(space.size)}
      </span>
    </div>
  );
}
