import { HardDrive } from 'lucide-react';

import type { Area } from '../area';
import { StoragePage } from './StoragePage';

export const area: Area = {
  path: 'storage',
  name: 'Storage',
  Icon: HardDrive,
  Page: StoragePage,
};
