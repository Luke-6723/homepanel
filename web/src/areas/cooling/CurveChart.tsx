import { useRef } from 'react';
import type { PointerEvent, ReactNode } from 'react';

import { formatCelsius } from '../overview/readings';
import type { CurvePoint } from './api';
import { CHART_FROM_CELSIUS, CHART_TO_CELSIUS, percentAt, toShare, withEnds } from './curve';

const speeds = [100, 75, 50, 25, 0];
const temperatures = [20, 40, 60, 80, 100];

interface CurveChartProps {
  curve: CurvePoint[];
  firmwareCurve: CurvePoint[] | null;
  averageCelsius: number | null;
  stopsWhenCool?: boolean;
  onMove: (index: number, target: CurvePoint) => void;
}

/** Positions in % need no fixed size, so the points stay round at every width. */
function toX(celsius: number): string {
  return `${(toShare(celsius) * 100).toFixed(2)}%`;
}

function toY(percent: number): string {
  return `${(100 - percent).toFixed(2)}%`;
}

interface LinesProps {
  curve: CurvePoint[];
  className: string;
  stopsWhenCool?: boolean;
}

function Lines({ curve, className, stopsWhenCool = false }: LinesProps): ReactNode {
  const points = withEnds(curve, stopsWhenCool);

  return points.slice(1).map((point, index) => {
    const start = points[index] ?? point;
    return (
      <line
        // The order of the points is all that tells them apart.
        key={index}
        className={className}
        x1={toX(start.celsius)}
        y1={toY(start.percent)}
        x2={toX(point.celsius)}
        y2={toY(point.percent)}
      />
    );
  });
}

function speedAt(curve: CurvePoint[], celsius: number, stopsWhenCool: boolean): number {
  if (stopsWhenCool && celsius < (curve[0]?.celsius ?? 0)) {
    return 0;
  }

  return percentAt(curve, celsius);
}

/** For the pointer only. The number fields beside it do the same by keyboard. */
export function CurveChart(props: CurveChartProps): ReactNode {
  const { curve, firmwareCurve, averageCelsius, stopsWhenCool = false, onMove } = props;
  const plot = useRef<SVGSVGElement>(null);

  const drag = (event: PointerEvent<SVGCircleElement>, index: number): void => {
    const box = plot.current?.getBoundingClientRect();
    if (box === undefined || !event.currentTarget.hasPointerCapture(event.pointerId)) {
      return;
    }
    const share = (event.clientX - box.left) / box.width;
    onMove(index, {
      celsius: CHART_FROM_CELSIUS + share * (CHART_TO_CELSIUS - CHART_FROM_CELSIUS),
      percent: 100 - ((event.clientY - box.top) / box.height) * 100,
    });
  };

  return (
    <div className="plot curve-plot" aria-hidden="true">
      <div className="scale">
        {speeds.map((speed) => (
          <span key={speed}>{speed}%</span>
        ))}
      </div>
      <svg ref={plot}>
        {speeds.map((speed) => (
          <line key={speed} className="curve-grid" x1="0" x2="100%" y1={toY(speed)} y2={toY(speed)} />
        ))}
        {firmwareCurve !== null && <Lines curve={firmwareCurve} className="curve-firmware" />}
        <Lines curve={curve} className="curve-own" stopsWhenCool={stopsWhenCool} />
        {averageCelsius !== null && (
          <>
            <line
              className="curve-now"
              x1={toX(averageCelsius)}
              x2={toX(averageCelsius)}
              y1="0"
              y2="100%"
            />
            <circle
              className="curve-now-point"
              cx={toX(averageCelsius)}
              cy={toY(speedAt(curve, averageCelsius, stopsWhenCool))}
              r="5"
            />
          </>
        )}
        {curve.map((point, index) => (
          <g key={index}>
            <circle className="curve-point" cx={toX(point.celsius)} cy={toY(point.percent)} r="8" />
            <circle
              className="curve-handle"
              cx={toX(point.celsius)}
              cy={toY(point.percent)}
              r="22"
              onPointerDown={(event) => {
                event.currentTarget.setPointerCapture(event.pointerId);
              }}
              onPointerMove={(event) => {
                drag(event, index);
              }}
            />
          </g>
        ))}
      </svg>
      <div className="times">
        {temperatures.map((celsius) => (
          <span key={celsius}>{formatCelsius(celsius)}</span>
        ))}
      </div>
    </div>
  );
}
