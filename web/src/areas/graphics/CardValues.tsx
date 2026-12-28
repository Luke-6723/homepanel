import type { ReactNode } from 'react';

import { UsageBar } from '../../components/UsageBar';
import { formatCelsius, formatMemory, formatPercent } from '../overview/readings';
import type { GraphicsState, Reading } from './api';

interface ValueProps {
  name: string;
  value: string;
  detail: string;
  /** From 0 to 1, for a bar below the value. */
  share?: number;
}

function Value({ name, value, detail, share }: ValueProps): ReactNode {
  return (
    <div className="rounded-2xl border bg-card p-4 shadow-sm/5 max-sm:p-3.5">
      <dt className="text-sm font-medium text-muted-foreground">{name}</dt>
      <dd className="mt-1.5 flex flex-col gap-1.5">
        <span className="text-2xl font-semibold tracking-tight tabular-nums">{value}</span>
        {share !== undefined && <UsageBar share={share} />}
        <span className="text-sm text-muted-foreground">{detail}</span>
      </dd>
    </div>
  );
}

function videoText({ encoder_percent: encoder, decoder_percent: decoder }: Reading): string {
  const parts: string[] = [];
  if (encoder !== null && encoder > 0) {
    parts.push(`${formatPercent(encoder)} video encoder`);
  }
  if (decoder !== null && decoder > 0) {
    parts.push(`${formatPercent(decoder)} video decoder`);
  }
  if (parts.length > 0) {
    return parts.join(', ');
  }
  if (encoder === null && decoder === null) {
    return 'Of the graphics processor';
  }

  return 'Video encoder and decoder idle';
}

function LoadValue({ reading }: { reading: Reading }): ReactNode {
  if (reading.load_percent === null) {
    return <Value name="Load" value="No reading" detail="The card does not measure it" />;
  }

  return (
    <Value
      name="Load"
      value={formatPercent(reading.load_percent)}
      detail={videoText(reading)}
      share={reading.load_percent / 100}
    />
  );
}

export function formatFan(percent: number): string {
  if (percent === 0) {
    return 'Off';
  }

  return formatPercent(percent);
}

function fanDetail({ percent }: GraphicsState): string {
  if (percent === null) {
    return 'Set by the card';
  }
  if (percent === 0) {
    return 'Off while the card is cool';
  }

  return `Set to ${formatPercent(percent)}`;
}

export function CardValues({ state }: { state: GraphicsState }): ReactNode {
  const { reading } = state;
  if (reading === null) {
    return null;
  }
  const average = formatCelsius(state.average_celsius ?? reading.celsius);

  return (
    <dl className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,150px),1fr))] gap-4 max-sm:gap-3">
      <Value
        name="Temperature"
        value={formatCelsius(reading.celsius)}
        detail={`${average} averaged`}
      />
      <LoadValue reading={reading} />
      <Value
        name="Memory"
        value={formatMemory(reading.memory_used_bytes)}
        detail={`of ${formatMemory(reading.memory_total_bytes)}`}
        share={reading.memory_used_bytes / reading.memory_total_bytes}
      />
      {reading.fan_percent !== null && (
        <Value name="Fan" value={formatFan(reading.fan_percent)} detail={fanDetail(state)} />
      )}
    </dl>
  );
}
