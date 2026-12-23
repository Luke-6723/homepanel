import './shares.css';

import { FolderTree } from 'lucide-react';

import type { Area } from '../area';
import { SharesPage } from './SharesPage';

export const area: Area = {
  path: 'shares',
  name: 'Shares',
  Icon: FolderTree,
  Page: SharesPage,
};
