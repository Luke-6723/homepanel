import { useLayoutEffect, useRef } from 'react';
import type { ReactNode } from 'react';

import { cn } from './ui/cn';

interface UsageBarProps {
  /** From 0 to 1. */
  share: number;
  isHigh?: boolean;
}

/** Decoration only: always write the numbers beside it. */
export function UsageBar({ share, isHigh = false }: UsageBarProps): ReactNode {
  const fill = useRef<HTMLSpanElement>(null);

  useLayoutEffect(() => {
    const percent = Math.min(Math.max(share, 0), 1) * 100;
    fill.current?.style.setProperty('width', `${String(percent)}%`);
  }, [share]);

  return (
    <div className="h-1.5 overflow-hidden rounded-full bg-(--usage-track)" aria-hidden="true">
      <span
        ref={fill}
        className={cn('block h-full rounded-full bg-chart', isHigh && 'bg-warning')}
      />
    </div>
  );
}
