import type { ReactNode } from 'react';

import { Badge } from '../../components/ui/badge';
import type { BadgeVariant } from '../../components/ui/badge';
import type { Disk } from './api';
import { healthState } from './describe';
import type { HealthState } from './describe';

const badges: Record<HealthState, { name: string; variant: BadgeVariant }> = {
  failing: { name: 'Failing', variant: 'error' },
  bad_sectors: { name: 'Bad sectors', variant: 'warning' },
  silent: { name: 'Did not answer', variant: 'warning' },
  healthy: { name: 'Healthy', variant: 'success' },
  unsupported: { name: 'No health report', variant: 'neutral' },
  unread: { name: 'Not read yet', variant: 'neutral' },
};

export function HealthBadge({ disk }: { disk: Disk }): ReactNode {
  const { name, variant } = badges[healthState(disk)];

  return <Badge variant={variant}>{name}</Badge>;
}
