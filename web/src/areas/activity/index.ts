import { History } from 'lucide-react';

import type { Area } from '../area';
import { ActivityPage } from './ActivityPage';

export const area: Area = {
  path: 'activity',
  name: 'Activity',
  Icon: History,
  Page: ActivityPage,
};
