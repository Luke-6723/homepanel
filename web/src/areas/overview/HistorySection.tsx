import { useCallback, useState } from 'react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { ResourceView } from '../../components/ResourceView';
import { CardSkeleton } from '../../components/Skeleton';
import type { LoadOptions } from '../../lib/api';
import { countOf } from '../../lib/format';
import { fetchHistory } from '../../lib/metrics';
import type { History, HistoryRange } from '../../lib/metrics';
import { useResource } from '../../lib/useResource';
import { HistoryChart } from './HistoryChart';
import { formatCelsius, formatPercent, formatRate, rangesFor } from './readings';

const REFRESH_MS = 60_000;
const DEFAULT_RETENTION_DAYS = 30;

function Charts({ history }: { history: History }): ReactNode {
  if (history.points.length === 0) {
    return <p>There is no history for this period yet. The first minute appears shortly.</p>;
  }

  return (
    <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,420px),1fr))] gap-4">
      <HistoryChart
        title="Processor"
        series={[{ reading: 'processor_percent', name: 'In use' }]}
        history={history}
        format={formatPercent}
        top={100}
      />
      <HistoryChart
        title="Memory"
        series={[{ reading: 'memory_percent', name: 'In use' }]}
        history={history}
        format={formatPercent}
        top={100}
      />
      <HistoryChart
        title="Network"
        series={[
          { reading: 'network_received', name: 'Received' },
          { reading: 'network_sent', name: 'Sent' },
        ]}
        history={history}
        format={formatRate}
      />
      <HistoryChart
        title="Disk activity"
        series={[
          { reading: 'disk_read', name: 'Read' },
          { reading: 'disk_written', name: 'Written' },
        ]}
        history={history}
        format={formatRate}
      />
      {typeof history.summary?.average.processor_celsius === 'number' && (
        <HistoryChart
          title="Processor temperature"
          series={[{ reading: 'processor_celsius', name: 'Temperature' }]}
          history={history}
          format={formatCelsius}
          top={100}
        />
      )}
    </div>
  );
}

export function HistorySection(): ReactNode {
  const [range, setRange] = useState<HistoryRange>('day');
  const load = useCallback((options: LoadOptions) => fetchHistory(range, options), [range]);
  const history = useResource(load, REFRESH_MS);
  const options = rangesFor(history.data?.retention_days ?? DEFAULT_RETENTION_DAYS);

  return (
    <section className="flex flex-col gap-4" aria-labelledby="history-heading">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 id="history-heading">History</h2>
        <label className="flex-row items-center gap-2.5">
          Period
          <select
            value={range}
            onChange={(event) => {
              const chosen = options.find((option) => option.range === event.target.value);
              setRange(chosen?.range ?? range);
            }}
          >
            {options.map((option) => (
              <option key={option.range} value={option.range}>
                {option.name}
              </option>
            ))}
          </select>
        </label>
      </div>
      <ResourceView
        resource={history}
        name="history"
        skeleton={
          <div className="grid auto-rows-fr grid-cols-[repeat(auto-fit,minmax(min(100%,420px),1fr))] gap-4">
            <CardSkeleton hasRows={false} className="min-h-70" />
            <CardSkeleton hasRows={false} className="min-h-70" />
            <CardSkeleton hasRows={false} className="min-h-70" />
            <CardSkeleton hasRows={false} className="min-h-70" />
          </div>
        }
      >
        {(loaded) => (
          <>
            <Charts history={loaded} />
            <p className="flex flex-wrap items-center gap-3 text-sm text-muted-foreground">
              Kept for {countOf(loaded.retention_days, 'day', 'days')}.
              <Link to="/settings">
                Change this in Settings
              </Link>
            </p>
          </>
        )}
      </ResourceView>
    </section>
  );
}
