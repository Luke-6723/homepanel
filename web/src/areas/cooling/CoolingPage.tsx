import type { ReactNode } from 'react';

import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { useLive } from '../../lib/useLive';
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
    <div className="live-value">
      <dt>{name}</dt>
      <dd>
        <span className="large">{value}</span>
        <span className="secondary line">{detail}</span>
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
        <p>
          This server has no fan controller that its kernel supports, or the driver is not loaded.
          Temperatures are shown all the same.
        </p>
      )}
      {hasFan && state.fault !== null && (
        <p className="cooling-fault">
          <span className="tag warning">Warning</span> The firmware has the fan, not your curve.{' '}
          {state.fault}
        </p>
      )}
      <dl className="live-values">
        <ProcessorValue state={state} />
        {hasFan && <FanValue state={state} />}
        {hasFan && <ControlValue state={state} />}
      </dl>
    </>
  );
}

export function CoolingPage(): ReactNode {
  const live = useLive(stateSchema, '/cooling/live');
  const hasFan = (live.data?.fans.length ?? 0) > 0;

  return (
    <>
      <PageTitle area="Cooling">{titleFor(live.data)}</PageTitle>
      <section className="cooling-section" aria-label="Right now">
        <ResourceView resource={live}>{(state) => <Situation state={state} />}</ResourceView>
      </section>
      <HistorySection hasFan={hasFan} />
      {live.data !== null && hasFan && <CurveForm state={live.data} />}
    </>
  );
}
