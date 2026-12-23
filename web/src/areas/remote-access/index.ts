import { Smartphone } from 'lucide-react';

import type { Area } from '../area';
import { RemoteAccessPage } from './RemoteAccessPage';
import './remote-access.css';

export const area: Area = {
  path: 'remote-access',
  name: 'Remote access',
  Icon: Smartphone,
  Page: RemoteAccessPage,
};
