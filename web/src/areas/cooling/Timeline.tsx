import type { ReactNode } from 'react';

import { Timeline, valueText } from '../../components/Timeline';
import type { Column, Plot, Scale } from '../../components/Timeline';
import { formatCelsius, roundUp } from '../overview/readings';
import type { CoolingHistory, CoolingPoint } from './api';

export const temperatureScale: Scale = { from: 20, to: 100, format: formatCelsius };

const wholeNumber = new Intl.NumberFormat(undefined, { maximumFractionDigits: 0 });

export function formatRpm(rpm: number): string {
  return `${wholeNumber.format(rpm)} RPM`;
}

function speedScale(history: CoolingHistory): Scale {
  const highest = Math.max(...history.points.map((point) => point.rpm ?? 0), 1000);

  return { from: 0, to: roundUp(highest), format: formatRpm };
}

interface CoolingTimelineProps {
  history: CoolingHistory;
  /** What the thin line shows, which depends on the period. */
  readingName: string;
  hasFan: boolean;
}

/** Temperature above fan speed. */
export function CoolingTimeline(props: CoolingTimelineProps): ReactNode {
  const { history, readingName, hasFan } = props;
  const plots: Plot<CoolingPoint>[] = [
    {
      title: 'Processor temperature',
      lines: [
        { reading: 'highest_celsius', className: 'line-reading' },
        { reading: 'average_celsius', className: 'line-first' },
      ],
      scale: temperatureScale,
    },
  ];
  const columns: Column<CoolingPoint>[] = [
    { name: readingName, text: (point) => valueText(point.highest_celsius, formatCelsius) },
    { name: 'Averaged', text: (point) => valueText(point.average_celsius, formatCelsius) },
  ];
  if (hasFan) {
    plots.push({
      title: 'Fan speed',
      lines: [{ reading: 'rpm', className: 'line-first' }],
      scale: speedScale(history),
    });
    columns.push({ name: 'Fan', text: (point) => valueText(point.rpm, formatRpm) });
  }

  return (
    <Timeline
      history={history}
      plots={plots}
      columns={columns}
      readingName={readingName}
      contents="temperature and fan speed"
    />
  );
}
