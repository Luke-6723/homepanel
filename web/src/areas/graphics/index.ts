import { Gpu } from 'lucide-react';

import type { Area } from '../area';
import { GraphicsPage } from './GraphicsPage';

export const area: Area = {
  path: 'graphics',
  name: 'Graphics card',
  Icon: Gpu,
  Page: GraphicsPage,
  needs: 'hasGraphicsCard',
};
