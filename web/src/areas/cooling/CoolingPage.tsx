import type { ReactNode } from 'react';

import { PageTitle } from '../../components/PageTitle';
import { CardSkeleton } from '../../components/Skeleton';
import { ResourceView } from '../../components/ResourceView';
import { Notice } from '../../components/Notice';
import { useLive } from '../../lib/useLive';
import { isLoading } from '../../lib/useResource';
import { formatCelsius, formatPercent } from '../overview/readings';
import { stateSchema } from './api';
import type { CoolingState } from './api';
import { CurveForm } from './CurveForm';
import { HistorySection } from './HistorySection';
import { formatRpm } from './Timeline';

function titleFor(state: CoolingState | null): string {
  if (state === null) {
    return 'Cooling';
  }
  if (state.fans.length === 0) {
    return 'No fan can be controlled';
  }
  if (state.is_controlling) {
    return 'The fan follows your curve';
  }

  return 'The firmware controls the fan';
}

function Value({ name, value, detail }: { name: string; value: string; detail: string }): ReactNode {
  return (
    <div className="rounded-2xl border bg-card p-4 shadow-sm/5 max-sm:p-3.5">
      <dt className="text-sm font-medium text-muted-foreground">{name}</dt>
      <dd className="mt-1.5">
        <span className="text-2xl font-semibold tracking-tight tabular-nums">{value}</span>
        <span className="block text-sm text-muted-foreground">{detail}</span>
      </dd>
    </div>
  );
}

function ProcessorValue({ state }: { state: CoolingState }): ReactNode {
  if (state.celsius === null) {
    return <Value name="Processor" value="No reading" detail="No sensor was found" />;
  }

  const average = formatCelsius(state.average_celsius ?? state.celsius);
  return (
    <Value name="Processor" value={formatCelsius(state.celsius)} detail={`${average} averaged`} />
  );
}

function FanValue({ state }: { state: CoolingState }): ReactNode {
  const rpm = state.fans.find((fan) => fan.id === state.fan_id)?.rpm ?? null;
  if (rpm === null) {
    return <Value name="Fan" value="Not chosen" detail="Choose it below, with the curve" />;
  }

  let detail = 'Set by the firmware';
  if (state.percent !== null) {
    detail = `Set to ${formatPercent(state.percent)}`;
  }
  return <Value name="Fan" value={formatRpm(rpm)} detail={detail} />;
}

function ControlValue({ state }: { state: CoolingState }): ReactNode {
  if (state.is_controlling) {
    return (
      <Value name="Control" value="Curve" detail="The firmware takes over if homepanel stops" />
    );
  }

  return <Value name="Control" value="Firmware" detail="The mainboard decides" />;
}

function Situation({ state }: { state: CoolingState }): ReactNode {
  const hasFan = state.fans.length > 0;

  return (
    <>
      {!hasFan && (
        <Notice variant="info">
          <p>
            This server has no fan controller that its kernel supports, or the driver is not loaded.
            Temperatures are shown all the same.
          </p>
        </Notice>
      )}
      {hasFan && state.fault !== null && (
        <Notice title="The firmware has the fan, not your curve">
          <p>{state.fault}</p>
        </Notice>
      )}
      <dl className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,150px),1fr))] gap-4 max-sm:gap-3">
        <ProcessorValue state={state} />
        {hasFan && <FanValue state={state} />}
        {hasFan && <ControlValue state={state} />}
      </dl>
    </>
  );
}

export function CoolingPage(): ReactNode {
  const live = useLive(stateSchema, '/cooling/live');
  // Most servers have one. This keeps its chart from moving the page later.
  const hasFan = live.data === null || live.data.fans.length > 0;

  return (
    <>
      <PageTitle area="Cooling" isLoading={isLoading(live)}>{titleFor(live.data)}</PageTitle>
      <section className="flex flex-col gap-4" aria-label="Right now">
        <ResourceView
          resource={live}
          name="values"
          skeleton={
            <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,150px),1fr))] gap-4 max-sm:gap-3">
              <CardSkeleton hasRows={false} className="min-h-28" />
              <CardSkeleton hasRows={false} className="min-h-28" />
              <CardSkeleton hasRows={false} className="min-h-28" />
            </div>
          }
        >
          {(state) => <Situation state={state} />}
        </ResourceView>
      </section>
      <HistorySection hasFan={hasFan} />
      {isLoading(live) && <CardSkeleton hasRows={false} className="h-130" />}
      {live.data !== null && hasFan && <CurveForm state={live.data} />}
    </>
  );
}
