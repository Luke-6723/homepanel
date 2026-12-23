import './settings.css';

import { Settings } from 'lucide-react';

import type { Area } from '../area';
import { SettingsPage } from './SettingsPage';

export const area: Area = {
  path: 'settings',
  name: 'Settings',
  Icon: Settings,
  Page: SettingsPage,
};
