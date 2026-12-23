import { useState } from 'react';
import type { PointerEvent, ReactNode } from 'react';

import { formatCelsius, formatPointTime, roundUp } from '../overview/readings';
import type { CoolingHistory, CoolingPoint } from './api';
import { Table, TableCell, TableHead, TableRow } from '../../components/ui/table';

const WIDTH = 1000;
const HEIGHT = 100;

type Reading = Exclude<keyof CoolingPoint, 'at'>;

interface Line {
  reading: Reading;
  className: string;
}

interface Scale {
  from: number;
  to: number;
  format: (value: number) => string;
}

const temperatureLines: Line[] = [
  { reading: 'highest_celsius', className: 'line-reading' },
  { reading: 'average_celsius', className: 'line-first' },
];
const speedLines: Line[] = [{ reading: 'rpm', className: 'line-first' }];
const temperatureScale: Scale = { from: 20, to: 100, format: formatCelsius };

const wholeNumber = new Intl.NumberFormat(undefined, { maximumFractionDigits: 0 });
const clock = new Intl.DateTimeFormat(undefined, { timeStyle: 'medium' });

export function formatRpm(rpm: number): string {
  return `${wholeNumber.format(rpm)} RPM`;
}

function speedScale(history: CoolingHistory): Scale {
  const highest = Math.max(...history.points.map((point) => point.rpm ?? 0), 1000);

  return { from: 0, to: roundUp(highest), format: formatRpm };
}

function valueText(value: number | null, format: (value: number) => string): string {
  if (value === null) {
    return 'No reading';
  }

  return format(value);
}

/** Within a few minutes the seconds matter. */
function timeText(at: number, history: CoolingHistory): string {
  if (history.seconds_per_point < 60) {
    return clock.format(at * 1000);
  }

  return formatPointTime(at, history.seconds_per_point);
}

function toX(at: number, history: CoolingHistory): number {
  return ((at - history.from) / (history.to - history.from)) * WIDTH;
}

/** Leaves a gap where readings are missing, for example while the server was off. */
function drawLine(history: CoolingHistory, reading: Reading, scale: Scale): string {
  let previousAt = -Infinity;
  let path = '';
  for (const point of history.points) {
    const value = point[reading];
    if (value === null) {
      continue;
    }
    const share = Math.min(Math.max((value - scale.from) / (scale.to - scale.from), 0), 1);
    const position = `${toX(point.at, history).toFixed(1)} ${((1 - share) * HEIGHT).toFixed(1)}`;
    if (point.at - previousAt > history.seconds_per_point) {
      path += `M${position}h0`;
    } else {
      path += `L${position}`;
    }
    previousAt = point.at;
  }

  return path;
}

function nearestPoint(event: PointerEvent, history: CoolingHistory): CoolingPoint | null {
  const plot = event.currentTarget.getBoundingClientRect();
  const share = (event.clientX - plot.left) / plot.width;
  const at = history.from + share * (history.to - history.from);
  let nearest: CoolingPoint | null = null;
  for (const point of history.points) {
    if (nearest === null || Math.abs(point.at - at) < Math.abs(nearest.at - at)) {
      nearest = point;
    }
  }

  return nearest;
}

interface PlotProps {
  title: string;
  history: CoolingHistory;
  lines: Line[];
  scale: Scale;
  pointed: CoolingPoint | null;
  onPoint: (at: number | null) => void;
}

function Plot({ title, history, lines, scale, pointed, onPoint }: PlotProps): ReactNode {
  return (
    <>
      <h3>{title}</h3>
      <div className="plot" aria-hidden="true">
        <div className="scale">
          <span>{scale.format(scale.to)}</span>
          <span>{scale.format((scale.from + scale.to) / 2)}</span>
          <span>{scale.format(scale.from)}</span>
        </div>
        <svg
          viewBox={`0 0 ${String(WIDTH)} ${String(HEIGHT)}`}
          preserveAspectRatio="none"
          onPointerMove={(event) => {
            onPoint(nearestPoint(event, history)?.at ?? null);
          }}
          onPointerLeave={() => {
            onPoint(null);
          }}
        >
          <path className="grid-line" d={`M0 0H${String(WIDTH)}M0 50H${String(WIDTH)}`} />
          <path className="grid-line" d={`M0 ${String(HEIGHT)}H${String(WIDTH)}`} />
          {lines.map(({ reading, className }) => (
            <path key={reading} className={className} d={drawLine(history, reading, scale)} />
          ))}
          {pointed !== null && (
            <path
              className="crosshair"
              d={`M${toX(pointed.at, history).toFixed(1)} 0V${String(HEIGHT)}`}
            />
          )}
        </svg>
      </div>
    </>
  );
}

interface TimelineProps {
  history: CoolingHistory;
  /** What the thin line shows, which depends on the period. */
  readingName: string;
  hasFan: boolean;
}

function ValueTable({ history, readingName, hasFan }: TimelineProps): ReactNode {
  return (
    <Table>
      <caption className="visually-hidden">Temperature and fan speed, newest first</caption>
      <thead>
        <tr>
          <TableHead>From</TableHead>
          <TableHead>{readingName}</TableHead>
          <TableHead>Averaged</TableHead>
          {hasFan && <TableHead>Fan</TableHead>}
        </tr>
      </thead>
      <tbody>
        {history.points.toReversed().map((point) => (
          <TableRow key={point.at}>
            <TableCell>{timeText(point.at, history)}</TableCell>
            <TableCell>{valueText(point.highest_celsius, formatCelsius)}</TableCell>
            <TableCell>{valueText(point.average_celsius, formatCelsius)}</TableCell>
            {hasFan && <TableCell>{valueText(point.rpm, formatRpm)}</TableCell>}
          </TableRow>
        ))}
      </tbody>
    </Table>
  );
}

function PointedValues({ point, history, readingName, hasFan }: TimelineProps & {
  point: CoolingPoint;
}): ReactNode {
  return (
    <span>
      {timeText(point.at, history)}: {readingName.toLowerCase()}{' '}
      <strong>{valueText(point.highest_celsius, formatCelsius)}</strong>, averaged{' '}
      <strong>{valueText(point.average_celsius, formatCelsius)}</strong>
      {hasFan && (
        <>
          , fan <strong>{valueText(point.rpm, formatRpm)}</strong>
        </>
      )}
    </span>
  );
}

/** Temperature above fan speed. Both share the time axis and the line under the pointer. */
export function Timeline(props: TimelineProps): ReactNode {
  const { history, readingName, hasFan } = props;
  const [pointedAt, setPointedAt] = useState<number | null>(null);
  const pointed = history.points.find((point) => point.at === pointedAt) ?? null;
  const [isTableOpen, setIsTableOpen] = useState(false);

  return (
    <figure className="chart timeline">
      <figcaption>
        <ul>
          <li>
            <svg className="line-key" viewBox="0 0 24 8" aria-hidden="true">
              <path className="line-first" d="M1 4H23" />
            </svg>
            Averaged
          </li>
          <li>
            <svg className="line-key" viewBox="0 0 24 8" aria-hidden="true">
              <path className="line-reading" d="M1 4H23" />
            </svg>
            {readingName}
          </li>
        </ul>
      </figcaption>
      <Plot
        title="Processor temperature"
        history={history}
        lines={temperatureLines}
        scale={temperatureScale}
        pointed={pointed}
        onPoint={setPointedAt}
      />
      {hasFan && (
        <Plot
          title="Fan speed"
          history={history}
          lines={speedLines}
          scale={speedScale(history)}
          pointed={pointed}
          onPoint={setPointedAt}
        />
      )}
      <div className="times timeline-times" aria-hidden="true">
        {pointed === null && (
          <>
            <span>{timeText(history.from, history)}</span>
            <span>{timeText(history.to, history)}</span>
          </>
        )}
        {pointed !== null && <PointedValues {...props} point={pointed} />}
      </div>
      <details
        onToggle={(event) => {
          setIsTableOpen(event.currentTarget.open);
        }}
      >
        <summary>
          Show values<span className="visually-hidden"> of temperature and fan speed</span>
        </summary>
        {isTableOpen && <ValueTable {...props} />}
      </details>
    </figure>
  );
}
