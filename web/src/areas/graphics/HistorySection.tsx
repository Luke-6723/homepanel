import { useCallback, useState } from 'react';
import type { ReactNode } from 'react';

import { ResourceView } from '../../components/ResourceView';
import { Section } from '../../components/Section';
import { Skeleton } from '../../components/Skeleton';
import { Timeline, valueText } from '../../components/Timeline';
import type { Column, Plot, Scale } from '../../components/Timeline';
import { CardPanel } from '../../components/ui/card';
import type { LoadOptions } from '../../lib/api';
import type { HistoryRange } from '../../lib/metrics';
import { useResource } from '../../lib/useResource';
import { temperatureScale } from '../cooling/Timeline';
import { formatCelsius, formatMemory, formatPercent, rangesFor } from '../overview/readings';
import { fetchGraphicsHistory } from './api';
import type { GraphicsHistory, GraphicsPoint } from './api';
import { formatFan } from './CardValues';

const REFRESH_MS = 60_000;
const DEFAULT_RETENTION_DAYS = 30;
const percentScale: Scale = { from: 0, to: 100, format: formatPercent };

const columns: Column<GraphicsPoint>[] = [
  { name: 'Highest', text: (point) => valueText(point.highest_celsius, formatCelsius) },
  { name: 'Averaged', text: (point) => valueText(point.average_celsius, formatCelsius) },
  { name: 'Fan', text: (point) => valueText(point.fan_percent, formatFan) },
  { name: 'Load', text: (point) => valueText(point.load_percent, formatPercent) },
  { name: 'Memory', text: (point) => valueText(point.memory_used_bytes, formatMemory) },
];

function plotsFor(memoryBytes: number): Plot<GraphicsPoint>[] {
  return [
    {
      title: 'Temperature',
      lines: [
        { reading: 'highest_celsius', className: 'line-reading' },
        { reading: 'average_celsius', className: 'line-first' },
      ],
      scale: temperatureScale,
    },
    {
      title: 'Fan speed',
      lines: [{ reading: 'fan_percent', className: 'line-first' }],
      scale: percentScale,
    },
    {
      title: 'Load',
      lines: [{ reading: 'load_percent', className: 'line-first' }],
      scale: percentScale,
    },
    {
      title: 'Memory',
      lines: [{ reading: 'memory_used_bytes', className: 'line-first' }],
      scale: { from: 0, to: memoryBytes, format: formatMemory },
    },
  ];
}

/** Only without a reading, for example while the driver is being replaced. */
function highestMemory(history: GraphicsHistory): number {
  return Math.max(...history.points.map((point) => point.memory_used_bytes ?? 0), 1);
}

interface HistorySectionProps {
  /** How much memory the card has. Null while it cannot be read. */
  memoryBytes: number | null;
}

export function HistorySection({ memoryBytes }: HistorySectionProps): ReactNode {
  const [range, setRange] = useState<HistoryRange>('hour');
  const load = useCallback((options: LoadOptions) => fetchGraphicsHistory(range, options), [range]);
  const history = useResource(load, REFRESH_MS);
  const periods = rangesFor(history.data?.retention_days ?? DEFAULT_RETENTION_DAYS);

  return (
    <Section
      title="History"
      action={
        <label className="flex-row items-center gap-2.5">
          Period
          <select
            value={range}
            onChange={(event) => {
              const chosen = periods.find((period) => period.range === event.target.value);
              setRange(chosen?.range ?? range);
            }}
          >
            {periods.map((period) => (
              <option key={period.range} value={period.range}>
                {period.name}
              </option>
            ))}
          </select>
        </label>
      }
    >
      <CardPanel className="flex flex-col gap-3">
        <ResourceView
          resource={history}
          name="history"
          skeleton={<Skeleton className="h-150 rounded-xl" />}
        >
          {(loaded) => (
            <>
              {loaded.points.length === 0 && (
                <p>There is no history for this period yet. The first minute appears shortly.</p>
              )}
              {loaded.points.length > 0 && (
                <Timeline
                  history={loaded}
                  plots={plotsFor(memoryBytes ?? highestMemory(loaded))}
                  columns={columns}
                  readingName="Highest"
                  contents="the graphics card"
                />
              )}
            </>
          )}
        </ResourceView>
      </CardPanel>
    </Section>
  );
}
