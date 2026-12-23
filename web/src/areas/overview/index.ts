import './overview.css';

import type { Area } from '../area';
import { OverviewPage } from './OverviewPage';
import { ProblemCount } from './ProblemCount';

export const area: Area = {
  path: 'overview',
  name: 'Overview',
  Page: OverviewPage,
  Badge: ProblemCount,
};
