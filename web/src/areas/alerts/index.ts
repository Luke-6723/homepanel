import { Bell } from 'lucide-react';

import type { Area } from '../area';
import './alerts.css';
import { AlertsPage } from './AlertsPage';

export const area: Area = {
  path: 'alerts',
  name: 'Alerts',
  Icon: Bell,
  Page: AlertsPage,
};
