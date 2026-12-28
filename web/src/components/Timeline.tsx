import { useState } from 'react';
import type { PointerEvent, ReactNode } from 'react';

import { formatPointTime } from '../areas/overview/readings';
import { Table, TableCell, TableHead, TableRow } from './ui/table';

const WIDTH = 1000;
const HEIGHT = 100;

interface TimePoint {
  at: number;
}

interface TimelineHistory<P> {
  from: number;
  to: number;
  seconds_per_point: number;
  points: P[];
}

interface Line<P> {
  /** The key of the reading it draws. */
  reading: Exclude<keyof P, 'at'>;
  className: string;
}

export interface Scale {
  from: number;
  to: number;
  format: (value: number) => string;
}

export interface Plot<P> {
  title: string;
  lines: Line<P>[];
  scale: Scale;
}

/** One value of a point, in words. */
export interface Column<P> {
  name: string;
  text: (point: P) => string;
}

const clock = new Intl.DateTimeFormat(undefined, { timeStyle: 'medium' });

export function valueText(value: number | null, format: (value: number) => string): string {
  if (value === null) {
    return 'No reading';
  }

  return format(value);
}

/** Within a few minutes the seconds matter. */
function timeText(at: number, secondsPerPoint: number): string {
  if (secondsPerPoint < 60) {
    return clock.format(at * 1000);
  }

  return formatPointTime(at, secondsPerPoint);
}

function toX<P>(at: number, history: TimelineHistory<P>): number {
  return ((at - history.from) / (history.to - history.from)) * WIDTH;
}

/** Leaves a gap where readings are missing, for example while the server was off. */
function drawLine<P extends TimePoint>(
  history: TimelineHistory<P>,
  reading: Line<P>['reading'],
  scale: Scale,
): string {
  let previousAt = -Infinity;
  let path = '';
  for (const point of history.points) {
    const value = point[reading];
    if (typeof value !== 'number') {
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

function nearestPoint<P extends TimePoint>(
  event: PointerEvent,
  history: TimelineHistory<P>,
): P | null {
  const plot = event.currentTarget.getBoundingClientRect();
  const share = (event.clientX - plot.left) / plot.width;
  const at = history.from + share * (history.to - history.from);
  let nearest: P | null = null;
  for (const point of history.points) {
    if (nearest === null || Math.abs(point.at - at) < Math.abs(nearest.at - at)) {
      nearest = point;
    }
  }

  return nearest;
}

interface PlotViewProps<P> {
  plot: Plot<P>;
  history: TimelineHistory<P>;
  pointed: P | null;
  onPoint: (at: number | null) => void;
}

function PlotView<P extends TimePoint>(props: PlotViewProps<P>): ReactNode {
  const { plot, history, pointed, onPoint } = props;
  const { title, lines, scale } = plot;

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
            <path
              key={String(reading)}
              className={className}
              d={drawLine(history, reading, scale)}
            />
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

interface TimelineProps<P> {
  history: TimelineHistory<P>;
  plots: Plot<P>[];
  columns: Column<P>[];
  /** What the thin line shows, beside the thick average. */
  readingName: string;
  /** Completes "Show values of", for example "temperature and fan speed". */
  contents: string;
}

function ValueTable<P extends TimePoint>(props: TimelineProps<P>): ReactNode {
  const { history, columns, contents } = props;

  return (
    <Table>
      <caption className="visually-hidden">Values of {contents}, newest first</caption>
      <thead>
        <tr>
          <TableHead>From</TableHead>
          {columns.map(({ name }) => (
            <TableHead key={name}>{name}</TableHead>
          ))}
        </tr>
      </thead>
      <tbody>
        {history.points.toReversed().map((point) => (
          <TableRow key={point.at}>
            <TableCell>{timeText(point.at, history.seconds_per_point)}</TableCell>
            {columns.map(({ name, text }) => (
              <TableCell key={name}>{text(point)}</TableCell>
            ))}
          </TableRow>
        ))}
      </tbody>
    </Table>
  );
}

function PointedValues<P extends TimePoint>(props: TimelineProps<P> & { point: P }): ReactNode {
  const { history, columns, point } = props;

  return (
    <span>
      {timeText(point.at, history.seconds_per_point)}
      {columns.map(({ name, text }, index) => (
        <span key={name}>
          {index === 0 && ': '}
          {index > 0 && ', '}
          {name.toLowerCase()} <strong>{text(point)}</strong>
        </span>
      ))}
    </span>
  );
}

/** Plots above each other. They share the time axis and the line under the pointer. */
export function Timeline<P extends TimePoint>(props: TimelineProps<P>): ReactNode {
  const { history, plots, readingName, contents } = props;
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
      {plots.map((plot) => (
        <PlotView
          key={plot.title}
          plot={plot}
          history={history}
          pointed={pointed}
          onPoint={setPointedAt}
        />
      ))}
      <div className="times timeline-times" aria-hidden="true">
        {pointed === null && (
          <>
            <span>{timeText(history.from, history.seconds_per_point)}</span>
            <span>{timeText(history.to, history.seconds_per_point)}</span>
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
          Show values<span className="visually-hidden"> of {contents}</span>
        </summary>
        {isTableOpen && <ValueTable {...props} />}
      </details>
    </figure>
  );
}
