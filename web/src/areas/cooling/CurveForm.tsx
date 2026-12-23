import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { useAction } from '../alerts/useAction';
import { changePlan } from './api';
import type { CoolingState, CurvePoint, Fan, Plan } from './api';
import { CurveChart } from './CurveChart';
import { movePoint } from './curve';

interface DraftPoint {
  celsius: string;
  percent: string;
}

type Field = keyof DraftPoint;

const saveNames: Record<Plan['control'], string> = {
  curve: 'Save curve',
  firmware: 'Use this curve',
};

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

/** Only fans that turn can cool. When none is known yet, all are offered. */
function fanChoices({ fans, fan_id: fanId }: CoolingState): Fan[] {
  if (fanId === null) {
    return fans;
  }

  return fans.filter((fan) => fan.id === fanId || (fan.rpm ?? 0) > 0);
}

function LineName({ line, children }: { line: string; children: ReactNode }): ReactNode {
  return (
    <span>
      <svg className="line-key" viewBox="0 0 24 8" aria-hidden="true">
        <line className={line} x1="1" y1="4" x2="23" y2="4" />
      </svg>
      {children}
    </span>
  );
}

export function CurveForm({ state }: { state: CoolingState }): ReactNode {
  const { plan, limits } = state;
  const [draft, setDraft] = useState(() => toDraft(plan.curve));
  const [chosenFan, setChosenFan] = useState<string | null>(null);
  const [drawn, setDrawn] = useState(plan.curve);
  const action = useAction(() => undefined);
  const fanId = chosenFan ?? state.fan_id;
  const choices = fanChoices(state);

  const show = (next: DraftPoint[]): void => {
    setDraft(next);
    setDrawn((current) => toDrawable(next) ?? current);
    action.clear();
  };

  const type = (index: number, field: Field, value: string): void => {
    show(
      draft.map((point, position) => {
        if (position === index) {
          return { ...point, [field]: value };
        }
        return point;
      }),
    );
  };

  const apply = (next: Plan, message: string): void => {
    action.run(async () => {
      await changePlan(next);
    }, message);
  };

  const save = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    apply({ control: 'curve', curve: toCurve(draft), fan_id: fanId }, 'Saved');
  };

  return (
    <form className="cooling-section" onSubmit={save} aria-labelledby="curve-heading">
      <h2 id="curve-heading">Fan curve</h2>
      <div className="row secondary">
        <LineName line="curve-own">Your curve</LineName>
        {state.firmware_curve !== null && (
          <LineName line="curve-firmware">Firmware curve</LineName>
        )}
      </div>
      <div className="curve-editor">
        <CurveChart
          curve={drawn}
          firmwareCurve={state.firmware_curve}
          averageCelsius={state.average_celsius}
          onMove={(index, target) => {
            show(toDraft(movePoint(drawn, index, target, limits)));
          }}
        />
        <table className="curve-points">
          <caption className="visually-hidden">Points of the curve</caption>
          <thead>
            <tr>
              <th scope="col">Averaged temperature</th>
              <th scope="col">Fan speed</th>
            </tr>
          </thead>
          <tbody>
            {draft.map((point, index) => (
              <tr key={index}>
                <td>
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
                        type(index, 'celsius', event.target.value);
                      }}
                    />
                    <span aria-hidden="true">°C</span>
                  </span>
                </td>
                <td>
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
                        type(index, 'percent', event.target.value);
                      }}
                    />
                    <span aria-hidden="true">%</span>
                  </span>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {choices.length > 1 && (
        <label className="fan-choice">
          Fan that cools the processor
          <select
            required
            value={fanId ?? ''}
            onChange={(event) => {
              setChosenFan(event.target.value);
              action.clear();
            }}
          >
            {fanId === null && <option value="">Choose a fan</option>}
            {choices.map((fan) => (
              <option key={fan.id} value={fan.id}>
                {fan.name}, {fan.rpm ?? 0} RPM
              </option>
            ))}
          </select>
        </label>
      )}
      <p className="secondary">
        Whatever the curve says, the fan runs at full speed when the processor reaches{' '}
        {limits.full_speed_celsius} °C.
      </p>
      {action.error !== null && <ErrorNotice error={action.error} />}
      <div className="row">
        <button type="submit" className="primary" aria-disabled={action.isBusy}>
          {saveNames[plan.control]}
        </button>
        <button
          type="button"
          onClick={() => {
            show(toDraft(state.default_curve));
          }}
        >
          Back to default
        </button>
        {plan.control === 'curve' && (
          <button
            type="button"
            aria-disabled={action.isBusy}
            onClick={() => {
              apply({ ...plan, control: 'firmware' }, 'The firmware controls the fan');
            }}
          >
            Use firmware control
          </button>
        )}
        <span role="status">{action.message}</span>
      </div>
    </form>
  );
}
