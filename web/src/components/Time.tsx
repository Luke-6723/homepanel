import type { ReactNode } from 'react';

import { formatTime, toIsoTime } from '../lib/format';

export function Time({ at }: { at: number }): ReactNode {
  return <time dateTime={toIsoTime(at)}>{formatTime(at)}</time>;
}
