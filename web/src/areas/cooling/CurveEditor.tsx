import { useState } from 'react';
import type { ReactNode } from 'react';

import { Table, TableCell, TableHead, TableRow } from '../../components/ui/table';
import type { CurvePoint, Limits } from './api';
import { CurveChart } from './CurveChart';
import { movePoint } from './curve';

interface DraftPoint {
  celsius: string;
  percent: string;
}

type Field = keyof DraftPoint;

function toDraft(curve: CurvePoint[]): DraftPoint[] {
  return curve.map(({ celsius, percent }) => ({
    celsius: String(celsius),
    percent: String(percent),
  }));
}

/** Half-typed numbers can be in any order, and the chart waits until they are not. */
function toDrawable(draft: DraftPoint[]): CurvePoint[] | null {
  const curve = toCurve(draft);
  const isDrawable = curve.every((point, index) => {
    const before = curve[index - 1];
    return before === undefined || point.celsius > before.celsius;
  });
  if (!isDrawable) {
    return null;
  }

  return curve;
}

function toCurve(draft: DraftPoint[]): CurvePoint[] {
  return draft.map(({ celsius, percent }) => ({
    celsius: Number(celsius),
    percent: Number(percent),
  }));
}

export interface CurveDraft {
  points: DraftPoint[];
  /** The last draft that can be drawn. */
  drawn: CurvePoint[];
  curve: CurvePoint[];
  show: (curve: CurvePoint[]) => void;
  type: (index: number, field: Field, value: string) => void;
}

/** A curve that is being edited. `onEdit` runs after every change. */
export function useCurveDraft(saved: CurvePoint[], onEdit: () => void): CurveDraft {
  const [points, setPoints] = useState(() => toDraft(saved));
  const [drawn, setDrawn] = useState(saved);

  const change = (next: DraftPoint[]): void => {
    setPoints(next);
    setDrawn((current) => toDrawable(next) ?? current);
    onEdit();
  };

  return {
    points,
    drawn,
    curve: toCurve(points),
    show: (curve) => {
      change(toDraft(curve));
    },
    type: (index, field, value) => {
      change(
        points.map((point, position) => {
          if (position === index) {
            return { ...point, [field]: value };
          }
          return point;
        }),
      );
    },
  };
}

interface CurveEditorProps {
  draft: CurveDraft;
  limits: Limits;
  firmwareCurve: CurvePoint[] | null;
  averageCelsius: number | null;
  stopsWhenCool?: boolean;
}

/** The chart with its points as number fields beside it. */
export function CurveEditor(props: CurveEditorProps): ReactNode {
  const { draft, limits, firmwareCurve, averageCelsius, stopsWhenCool = false } = props;

  return (
    <div className="curve-editor">
      <CurveChart
        curve={draft.drawn}
        firmwareCurve={firmwareCurve}
        averageCelsius={averageCelsius}
        stopsWhenCool={stopsWhenCool}
        onMove={(index, target) => {
          draft.show(movePoint(draft.drawn, index, target, limits));
        }}
      />
      <div className="overflow-hidden rounded-xl border [&_thead_th]:border-t-0">
        <Table>
          <caption className="visually-hidden">Points of the curve</caption>
          <thead>
            <tr>
              <TableHead>Averaged temperature</TableHead>
              <TableHead>Fan speed</TableHead>
            </tr>
          </thead>
          <tbody>
            {draft.points.map((point, index) => (
              <TableRow key={index}>
                <TableCell>
                  <span className="unit-field">
                    <input
                      type="number"
                      inputMode="numeric"
                      aria-label={`Temperature of point ${String(index + 1)} in °C`}
                      min={limits.min_celsius}
                      max={limits.max_celsius}
                      required
                      value={point.celsius}
                      onChange={(event) => {
                        draft.type(index, 'celsius', event.target.value);
                      }}
                    />
                    <span aria-hidden="true">°C</span>
                  </span>
                </TableCell>
                <TableCell>
                  <span className="unit-field">
                    <input
                      type="number"
                      inputMode="numeric"
                      aria-label={`Fan speed of point ${String(index + 1)} in %`}
                      min={limits.min_percent}
                      max={100}
                      required
                      value={point.percent}
                      onChange={(event) => {
                        draft.type(index, 'percent', event.target.value);
                      }}
                    />
                    <span aria-hidden="true">%</span>
                  </span>
                </TableCell>
              </TableRow>
            ))}
          </tbody>
        </Table>
      </div>
    </div>
  );
}
