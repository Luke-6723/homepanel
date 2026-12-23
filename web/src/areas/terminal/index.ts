import './terminal.css';

import { SquareTerminal } from 'lucide-react';

import type { Area } from '../area';
import { TerminalArea } from './TerminalArea';

export const area: Area = {
  path: 'terminal',
  name: 'Terminal',
  Icon: SquareTerminal,
  Page: TerminalArea,
};
