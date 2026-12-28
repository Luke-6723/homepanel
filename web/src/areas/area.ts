import type { LucideIcon } from 'lucide-react';
import type { ComponentType } from 'react';

import type { Hardware } from '../lib/hardware';

/** One entry in the navigation, with its page. */
export interface Area {
  /** The first part of the address, for example `docker`. */
  path: string;
  name: string;
  Icon: LucideIcon;
  Page: ComponentType;
  /** Not in the navigation of a server without this. */
  needs?: keyof Hardware;
  /** Shows a count beside the name, such as the number of open problems. */
  Badge?: ComponentType;
}
