import type { ReactNode } from 'react';

import type { History, Reading } from '../../lib/metrics';
import { drawArea, drawLine, HEIGHT, WIDTH } from './drawing';

interface SparklineProps {
  history: History | null;
  reading: Reading;
  /** The top of the scale. Without it the highest value decides. */
  top?: number;
}

/** Decoration only: the History section has the same readings with a scale. */
export function Sparkline({ history, reading, top: fixedTop }: SparklineProps): ReactNode {
  if (history === null) {
    return <div className="h-10" />;
  }
  const highest = Math.max(...history.points.map((point) => point[reading] ?? 0), 1);
  const top = fixedTop ?? highest;

  return (
    <svg
      aria-hidden="true"
      className="h-10 w-full overflow-visible"
      viewBox={`0 0 ${String(WIDTH)} ${String(HEIGHT)}`}
      preserveAspectRatio="none"
    >
      <path className="fill-chart/14" d={drawArea(history, reading, top)} />
      <path
        className="fill-none stroke-chart stroke-[1.5px]"
        vectorEffect="non-scaling-stroke"
        d={drawLine(history, reading, top)}
      />
    </svg>
  );
}
