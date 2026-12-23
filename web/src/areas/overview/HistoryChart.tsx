import { useState } from 'react';
import type { PointerEvent, ReactNode } from 'react';

import type { History, HistoryPoint, Reading } from '../../lib/metrics';
import { drawArea, drawLine, HEIGHT, toX, WIDTH } from './drawing';
import { formatPointTime, roundUp } from './readings';
import { Table, TableCell, TableHead, TableRow } from '../../components/ui/table';

export interface Series {
  reading: Reading;
  name: string;
}

interface HistoryChartProps {
  title: string;
  /** At most two. The second line is dashed, so that they differ without colour. */
  series: Series[];
  history: History;
  format: (value: number) => string;
  /** The top of the scale. Without it the highest value decides. */
  top?: number;
}

const lineClasses = ['line-first', 'line-second'];

function findTop(history: History, series: Series[], fixedTop?: number): number {
  const values = history.points.flatMap((point) => series.map(({ reading }) => point[reading] ?? 0));
  const highest = Math.max(...values, fixedTop ?? 1);

  return roundUp(highest);
}

function nearestPoint(event: PointerEvent, history: History): HistoryPoint | null {
  const plot = event.currentTarget.getBoundingClientRect();
  const share = (event.clientX - plot.left) / plot.width;
  const at = history.from + share * (history.to - history.from);
  let nearest: HistoryPoint | null = null;
  for (const point of history.points) {
    if (nearest === null || Math.abs(point.at - at) < Math.abs(nearest.at - at)) {
      nearest = point;
    }
  }

  return nearest;
}

function LineKey({ index }: { index: number }): ReactNode {
  return (
    <svg className="line-key" viewBox="0 0 24 8" aria-hidden="true">
      <path className={lineClasses[index]} d="M1 4H23" />
    </svg>
  );
}

function valueText(value: number | null | undefined, format: (value: number) => string): string {
  if (value === null || value === undefined) {
    return 'No reading';
  }

  return format(value);
}

function ValueTable({ title, series, history, format }: HistoryChartProps): ReactNode {
  return (
    <Table>
      <caption className="visually-hidden">{title}, newest first</caption>
      <thead>
        <tr>
          <TableHead>From</TableHead>
          {series.map(({ reading, name }) => (
            <TableHead key={reading} scope="col">
              {name}
            </TableHead>
          ))}
        </tr>
      </thead>
      <tbody>
        {history.points.toReversed().map((point) => (
          <TableRow key={point.at}>
            <TableCell>{formatPointTime(point.at, history.seconds_per_point)}</TableCell>
            {series.map(({ reading }) => (
              <TableCell key={reading}>{valueText(point[reading], format)}</TableCell>
            ))}
          </TableRow>
        ))}
      </tbody>
    </Table>
  );
}

export function HistoryChart(props: HistoryChartProps): ReactNode {
  const { title, series, history, format, top: fixedTop } = props;
  const [pointed, setPointed] = useState<HistoryPoint | null>(null);
  const [isTableOpen, setIsTableOpen] = useState(false);
  const top = findTop(history, series, fixedTop);
  const { summary, seconds_per_point: secondsPerPoint } = history;

  return (
    <figure className="chart rounded-2xl border bg-card p-5 shadow-sm/5">
      <figcaption>
        <h3>{title}</h3>
        <ul>
          {series.map(({ reading, name }, index) => (
            <li key={reading}>
              {series.length > 1 && <LineKey index={index} />}
              {series.length > 1 && `${name}: `}
              <span>average</span> <strong>{valueText(summary?.average[reading], format)}</strong>, peak{' '}
              <strong>{valueText(summary?.highest[reading], format)}</strong>
            </li>
          ))}
        </ul>
      </figcaption>
      <div className="plot" aria-hidden="true">
        <div className="scale">
          <span>{format(top)}</span>
          <span>{format(top / 2)}</span>
          <span>{format(0)}</span>
        </div>
        <svg
          viewBox={`0 0 ${String(WIDTH)} ${String(HEIGHT)}`}
          preserveAspectRatio="none"
          onPointerMove={(event) => {
            setPointed(nearestPoint(event, history));
          }}
          onPointerLeave={() => {
            setPointed(null);
          }}
        >
          <path className="grid-line" d={`M0 0H${String(WIDTH)}M0 50H${String(WIDTH)}`} />
          <path className="grid-line" d={`M0 ${String(HEIGHT)}H${String(WIDTH)}`} />
          {series.slice(0, 1).map(({ reading }) => (
            <path key={reading} className="area-first" d={drawArea(history, reading, top)} />
          ))}
          {series.map(({ reading }, index) => (
            <path
              key={reading}
              className={lineClasses[index]}
              d={drawLine(history, reading, top)}
            />
          ))}
          {pointed !== null && (
            <path
              className="crosshair"
              d={`M${toX(pointed.at, history).toFixed(1)} 0V${String(HEIGHT)}`}
            />
          )}
        </svg>
        <div className="times">
          {pointed === null && (
            <>
              <span>{formatPointTime(history.from, secondsPerPoint)}</span>
              <span>{formatPointTime(history.to, secondsPerPoint)}</span>
            </>
          )}
          {pointed !== null && (
            <span>
              {formatPointTime(pointed.at, secondsPerPoint)}:{' '}
              <strong>
                {series.map(({ reading }) => valueText(pointed[reading], format)).join(' and ')}
              </strong>
            </span>
          )}
        </div>
      </div>
      <details
        onToggle={(event) => {
          setIsTableOpen(event.currentTarget.open);
        }}
      >
        <summary>
          Show values<span className="visually-hidden"> of {title}</span>
        </summary>
        {isTableOpen && <ValueTable {...props} />}
      </details>
    </figure>
  );
}
