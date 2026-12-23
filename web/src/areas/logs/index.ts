import './logs.css';

import { ScrollText } from 'lucide-react';

import type { Area } from '../area';
import { LogsPage } from './LogsPage';

export const area: Area = {
  path: 'logs',
  name: 'Logs',
  Icon: ScrollText,
  Page: LogsPage,
};
