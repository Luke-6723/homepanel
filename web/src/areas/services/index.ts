import './services.css';

import { Cog } from 'lucide-react';

import type { Area } from '../area';
import { ServicesPage } from './ServicesPage';

export const area: Area = {
  path: 'services',
  name: 'Services',
  Icon: Cog,
  Page: ServicesPage,
};
