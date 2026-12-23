import type { ReactNode } from 'react';

import { UsageBar } from '../../components/UsageBar';
import type { LiveReadings, Part } from '../../lib/metrics';
import {
  formatCelsius,
  formatMemory,
  formatPercent,
  formatRate,
  formatUptime,
} from './readings';

const partNames: Record<Part, string> = {
  processor: 'Processor',
  graphics: 'Graphics card',
  memory: 'Memory',
  mainboard: 'Mainboard',
};

function Value({ name, children }: { name: string; children: ReactNode }): ReactNode {
  return (
    <div className="live-value">
      <dt>{name}</dt>
      <dd>{children}</dd>
    </div>
  );
}

function Pair({ name, value }: { name: string; value: string }): ReactNode {
  return (
    <span className="pair">
      <span className="secondary">{name}</span> <strong>{value}</strong>
    </span>
  );
}

export function LiveValues({ readings }: { readings: LiveReadings }): ReactNode {
  const memoryShare = readings.memory_used_bytes / readings.memory_total_bytes;

  return (
    <dl className="live-values">
      <Value name="Processor">
        <span className="large">{formatPercent(readings.processor_percent)}</span>
        <span className="secondary line">of {readings.processor_threads} threads</span>
        <UsageBar share={readings.processor_percent / 100} />
      </Value>
      <Value name="Memory">
        <span className="large">{formatPercent(memoryShare * 100)}</span>
        <span className="secondary line">
          {formatMemory(readings.memory_used_bytes)} of {formatMemory(readings.memory_total_bytes)}
        </span>
        <UsageBar share={memoryShare} />
      </Value>
      <Value name="Uptime">
        <span className="large">{formatUptime(readings.uptime_seconds)}</span>
      </Value>
      <Value name="Network">
        <Pair name="Received" value={formatRate(readings.network_received)} />
        <Pair name="Sent" value={formatRate(readings.network_sent)} />
      </Value>
      <Value name="Disk activity">
        <Pair name="Read" value={formatRate(readings.disk_read)} />
        <Pair name="Written" value={formatRate(readings.disk_written)} />
      </Value>
      <Value name="Temperature">
        {readings.temperatures.map(({ part, celsius }) => (
          <Pair key={part} name={partNames[part]} value={formatCelsius(celsius)} />
        ))}
        {readings.temperatures.length === 0 && (
          <span className="secondary">No sensor was found.</span>
        )}
      </Value>
    </dl>
  );
}
