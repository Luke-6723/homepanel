import { Fan } from 'lucide-react';

import type { Area } from '../area';
import './cooling.css';
import { CoolingPage } from './CoolingPage';

export const area: Area = {
  path: 'cooling',
  name: 'Cooling',
  Icon: Fan,
  Page: CoolingPage,
};
