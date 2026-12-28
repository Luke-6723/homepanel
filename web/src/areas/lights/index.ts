import { Lightbulb } from 'lucide-react';

import type { Area } from '../area';
import './lights.css';
import { LightsPage } from './LightsPage';

export const area: Area = {
  path: 'lights',
  name: 'Lights',
  Icon: Lightbulb,
  Page: LightsPage,
  needs: 'hasLights',
};
