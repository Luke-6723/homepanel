import { useCallback, useState } from 'react';
import type { ReactNode } from 'react';

import { ResourceView } from '../../components/ResourceView';
import { Skeleton } from '../../components/Skeleton';
import { Section } from '../../components/Section';
import { CardPanel } from '../../components/ui/card';
import type { LoadOptions } from '../../lib/api';
import { useResource } from '../../lib/useResource';
import { rangesFor } from '../overview/readings';
import { fetchCoolingHistory } from './api';
import type { CoolingRange } from './api';
import { CoolingTimeline } from './Timeline';

const RECENT_REFRESH_MS = 5000;
const REFRESH_MS = 60_000;
const DEFAULT_RETENTION_DAYS = 30;

interface PeriodOption {
  range: CoolingRange;
  name: string;
}

function periodsFor(retentionDays: number): PeriodOption[] {
  return [{ range: 'recent', name: 'Last 10 minutes' }, ...rangesFor(retentionDays)];
}

function refreshFor(range: CoolingRange): number {
  if (range === 'recent') {
    return RECENT_REFRESH_MS;
  }

  return REFRESH_MS;
}

function readingNameFor(range: CoolingRange): string {
  if (range === 'recent') {
    return 'Measured';
  }

  return 'Highest';
}

export function HistorySection({ hasFan }: { hasFan: boolean }): ReactNode {
  const [range, setRange] = useState<CoolingRange>('recent');
  const load = useCallback((options: LoadOptions) => fetchCoolingHistory(range, options), [range]);
  const history = useResource(load, refreshFor(range));
  const periods = periodsFor(history.data?.retention_days ?? DEFAULT_RETENTION_DAYS);

  return (
    <Section
      title="Temperature and fan speed"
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
          skeleton={<Skeleton className="h-96 rounded-xl" />}
        >
          {(loaded) => (
            <>
              {loaded.points.length === 0 && (
                <p>There is no history for this period yet. The first minute appears shortly.</p>
              )}
              {loaded.points.length > 0 && (
                <CoolingTimeline
                  history={loaded}
                  readingName={readingNameFor(range)}
                  hasFan={hasFan}
                />
              )}
            </>
          )}
        </ResourceView>
      </CardPanel>
    </Section>
  );
}
