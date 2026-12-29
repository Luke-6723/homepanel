import { CirclePlay } from 'lucide-react';

import type { Area } from '../area';
import { RunnersPage } from './RunnersPage';

export const area: Area = {
  path: 'runners',
  name: 'Runners',
  Icon: CirclePlay,
  Page: RunnersPage,
  needs: 'hasRunners',
};
