import { ArrowDownUp, Clock, Cpu, HardDrive, MemoryStick, Thermometer } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import type { ReactNode } from 'react';

import type { History, LiveReadings, Part } from '../../lib/metrics';
import {
  formatCelsius,
  formatMemory,
  formatPercent,
  formatRate,
  formatUptime,
} from './readings';
import { Sparkline } from './Sparkline';

const partNames: Record<Part, string> = {
  processor: 'Processor',
  graphics: 'Graphics card',
  memory: 'Memory',
  mainboard: 'Mainboard',
};

interface ValueProps {
  name: string;
  Icon: LucideIcon;
  children: ReactNode;
}

function Value({ name, Icon, children }: ValueProps): ReactNode {
  return (
    <div className="flex min-w-0 flex-col gap-3 rounded-2xl border bg-card p-4 shadow-sm/5 max-sm:p-3.5">
      <dt className="flex items-center gap-2 text-sm font-medium text-muted-foreground">
        <Icon className="size-4" />
        {name}
      </dt>
      <dd className="flex flex-1 flex-col justify-between gap-3">{children}</dd>
    </div>
  );
}

function Large({ value, note }: { value: string; note: ReactNode }): ReactNode {
  return (
    <div className="flex flex-wrap items-baseline justify-between gap-x-3">
      <span className="text-2xl font-semibold tracking-tight tabular-nums">{value}</span>
      <span className="text-sm text-muted-foreground">{note}</span>
    </div>
  );
}

function Pair({ name, value }: { name: string; value: string }): ReactNode {
  return (
    <span className="flex flex-wrap items-baseline justify-between gap-x-3 text-sm">
      <span className="text-muted-foreground">{name}</span>
      <strong className="font-semibold tabular-nums">{value}</strong>
    </span>
  );
}

interface LiveValuesProps {
  readings: LiveReadings;
  /** The last hour, for the small graphs. */
  recent: History | null;
}

export function LiveValues({ readings, recent }: LiveValuesProps): ReactNode {
  const memoryPercent = (readings.memory_used_bytes / readings.memory_total_bytes) * 100;
  const used = formatMemory(readings.memory_used_bytes);
  const total = formatMemory(readings.memory_total_bytes);

  return (
    <dl className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,270px),1fr))] gap-4 max-sm:grid-cols-2 max-sm:gap-3">
      <Value name="Processor" Icon={Cpu}>
        <Large
          value={formatPercent(readings.processor_percent)}
          note={`of ${String(readings.processor_threads)} threads`}
        />
        <Sparkline history={recent} reading="processor_percent" top={100} />
      </Value>
      <Value name="Memory" Icon={MemoryStick}>
        <Large value={formatPercent(memoryPercent)} note={`${used} of ${total}`} />
        <Sparkline history={recent} reading="memory_percent" top={100} />
      </Value>
      <Value name="Temperature" Icon={Thermometer}>
        <div>
          {readings.temperatures.map(({ part, celsius }) => (
            <Pair key={part} name={partNames[part]} value={formatCelsius(celsius)} />
          ))}
          {readings.temperatures.length === 0 && (
            <span className="text-sm text-muted-foreground">No sensor was found.</span>
          )}
        </div>
        <Sparkline history={recent} reading="processor_celsius" top={100} />
      </Value>
      <Value name="Network" Icon={ArrowDownUp}>
        <div>
          <Pair name="Received" value={formatRate(readings.network_received)} />
          <Pair name="Sent" value={formatRate(readings.network_sent)} />
        </div>
        <Sparkline history={recent} reading="network_received" />
      </Value>
      <Value name="Disk activity" Icon={HardDrive}>
        <div>
          <Pair name="Read" value={formatRate(readings.disk_read)} />
          <Pair name="Written" value={formatRate(readings.disk_written)} />
        </div>
        <Sparkline history={recent} reading="disk_written" />
      </Value>
      <Value name="Uptime" Icon={Clock}>
        <span className="text-2xl font-semibold tracking-tight">
          {formatUptime(readings.uptime_seconds)}
        </span>
      </Value>
    </dl>
  );
}
