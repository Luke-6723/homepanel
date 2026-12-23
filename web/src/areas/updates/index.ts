import './updates.css';

import { PackageCheck } from 'lucide-react';

import type { Area } from '../area';
import { UpdatesPage } from './UpdatesPage';

export const area: Area = {
  path: 'updates',
  name: 'Updates',
  Icon: PackageCheck,
  Page: UpdatesPage,
};
