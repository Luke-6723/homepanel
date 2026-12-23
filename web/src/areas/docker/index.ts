import { Container } from 'lucide-react';

import type { Area } from '../area';
import { DockerPage } from './DockerPage';

export const area: Area = {
  path: 'docker',
  name: 'Docker',
  Icon: Container,
  Page: DockerPage,
};
