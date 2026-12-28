import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Button } from '../../components/ui/button';
import { Section } from '../../components/Section';
import { CardPanel } from '../../components/ui/card';
import { useAction } from '../alerts/useAction';
import { changePlan } from './api';
import type { CoolingState, Fan, Plan } from './api';
import { CurveEditor, useCurveDraft } from './CurveEditor';

const saveNames: Record<Plan['control'], string> = {
  curve: 'Save curve',
  firmware: 'Use this curve',
};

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
  const [chosenFan, setChosenFan] = useState<string | null>(null);
  const action = useAction(() => undefined);
  const draft = useCurveDraft(plan.curve, action.clear);
  const fanId = chosenFan ?? state.fan_id;
  const choices = fanChoices(state);

  const apply = (next: Plan, message: string): void => {
    action.run(async () => {
      await changePlan(next);
    }, message);
  };

  const save = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    apply({ control: 'curve', curve: draft.curve, fan_id: fanId }, 'Saved');
  };

  return (
    <Section title="Fan curve">
      <CardPanel>
        <form className="flex flex-col gap-4" onSubmit={save} aria-label="Fan curve">
          <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm text-muted-foreground">
            <LineName line="curve-own">Your curve</LineName>
            {state.firmware_curve !== null && (
              <LineName line="curve-firmware">Firmware curve</LineName>
            )}
          </div>
          <CurveEditor
            draft={draft}
            limits={limits}
            firmwareCurve={state.firmware_curve}
            averageCelsius={state.average_celsius}
          />
          {choices.length > 1 && (
            <label className="max-w-80">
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
          <p className="text-sm text-muted-foreground">
            Whatever the curve says, the fan runs at full speed when the processor reaches{' '}
            {limits.full_speed_celsius} °C.
          </p>
          {action.error !== null && <ErrorNotice error={action.error} />}
          <div className="flex flex-wrap items-center gap-3">
            <Button type="submit" variant="default" aria-disabled={action.isBusy}>
              {saveNames[plan.control]}
            </Button>
            <Button
              onClick={() => {
                draft.show(state.default_curve);
              }}
            >
              Back to default
            </Button>
            {plan.control === 'curve' && (
              <Button
                aria-disabled={action.isBusy}
                onClick={() => {
                  apply({ ...plan, control: 'firmware' }, 'The firmware controls the fan');
                }}
              >
                Use firmware control
              </Button>
            )}
            <span role="status">{action.message}</span>
          </div>
        </form>
      </CardPanel>
    </Section>
  );
}
