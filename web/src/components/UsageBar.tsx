import { useLayoutEffect, useRef } from 'react';
import type { ReactNode } from 'react';

interface UsageBarProps {
  /** From 0 to 1. */
  share: number;
}

/** Decoration only: always write the numbers beside it. */
export function UsageBar({ share }: UsageBarProps): ReactNode {
  const fill = useRef<HTMLSpanElement>(null);

  useLayoutEffect(() => {
    const percent = Math.min(Math.max(share, 0), 1) * 100;
    fill.current?.style.setProperty('width', `${String(percent)}%`);
  }, [share]);

  return (
    <div className="usage" aria-hidden="true">
      <span ref={fill} />
    </div>
  );
}
