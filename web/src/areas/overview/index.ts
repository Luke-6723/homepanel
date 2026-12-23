import './overview.css';

import { LayoutDashboard } from 'lucide-react';

import type { Area } from '../area';
import { OverviewPage } from './OverviewPage';
import { ProblemCount } from './ProblemCount';

export const area: Area = {
  path: 'overview',
  name: 'Overview',
  Icon: LayoutDashboard,
  Page: OverviewPage,
  Badge: ProblemCount,
};
