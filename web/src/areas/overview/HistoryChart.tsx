import { useState } from 'react';
import type { PointerEvent, ReactNode } from 'react';

import type { History, HistoryPoint, Reading } from '../../lib/metrics';
import { formatPointTime, roundUp } from './readings';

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

const WIDTH = 1000;
const HEIGHT = 100;
const lineClasses = ['line-first', 'line-second'];

function findTop(history: History, series: Series[], fixedTop?: number): number {
  const values = history.points.flatMap((point) => series.map(({ reading }) => point[reading] ?? 0));
  const highest = Math.max(...values, fixedTop ?? 1);

  return roundUp(highest);
}

function toX(at: number, history: History): number {
  return ((at - history.from) / (history.to - history.from)) * WIDTH;
}

/** Leaves a gap where readings are missing, for example while the server was off. */
function drawLine(history: History, reading: Reading, top: number): string {
  let previousAt = -Infinity;
  let path = '';
  for (const point of history.points) {
    const value = point[reading];
    if (value === null) {
      continue;
    }
    const x = toX(point.at, history).toFixed(1);
    const y = (HEIGHT - (value / top) * HEIGHT).toFixed(1);
    if (point.at - previousAt > history.seconds_per_point) {
      path += `M${x} ${y}h0`;
    } else {
      path += `L${x} ${y}`;
    }
    previousAt = point.at;
  }

  return path;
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
    <table>
      <caption className="visually-hidden">{title}, newest first</caption>
      <thead>
        <tr>
          <th scope="col">From</th>
          {series.map(({ reading, name }) => (
            <th key={reading} scope="col">
              {name}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {history.points.toReversed().map((point) => (
          <tr key={point.at}>
            <td>{formatPointTime(point.at, history.seconds_per_point)}</td>
            {series.map(({ reading }) => (
              <td key={reading}>{valueText(point[reading], format)}</td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export function HistoryChart(props: HistoryChartProps): ReactNode {
  const { title, series, history, format, top: fixedTop } = props;
  const [pointed, setPointed] = useState<HistoryPoint | null>(null);
  const [isTableOpen, setIsTableOpen] = useState(false);
  const top = findTop(history, series, fixedTop);
  const { summary, seconds_per_point: secondsPerPoint } = history;

  return (
    <figure className="chart">
      <figcaption>
        <h3>{title}</h3>
        <ul>
          {series.map(({ reading, name }, index) => (
            <li key={reading}>
              {series.length > 1 && <LineKey index={index} />}
              {series.length > 1 && `${name}: `}
              <span>average</span> <strong>{valueText(summary?.average[reading], format)}</strong>, highest minute{' '}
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
