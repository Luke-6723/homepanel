import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Section } from '../../components/Section';
import { Button } from '../../components/ui/button';
import { CardPanel } from '../../components/ui/card';
import { useAction } from '../alerts/useAction';
import { CurveEditor, useCurveDraft } from '../cooling/CurveEditor';
import { changePlan } from './api';
import type { GraphicsState, Plan } from './api';

const saveNames: Record<Plan['control'], string> = {
  curve: 'Save curve',
  card: 'Use this curve',
};

export function FanCurveForm({ state }: { state: GraphicsState }): ReactNode {
  const { plan, limits } = state;
  const action = useAction(() => undefined);
  const draft = useCurveDraft(plan.curve, action.clear);
  const [stopsWhenCool, setStopsWhenCool] = useState(plan.stops_when_cool);

  const apply = (next: Plan, message: string): void => {
    action.run(async () => {
      await changePlan(next);
    }, message);
  };

  const save = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    apply({ control: 'curve', curve: draft.curve, stops_when_cool: stopsWhenCool }, 'Saved');
  };

  return (
    <Section title="Fan curve">
      <CardPanel>
        <form className="flex flex-col gap-4" onSubmit={save} aria-label="Fan curve">
          <CurveEditor
            draft={draft}
            limits={limits}
            firmwareCurve={null}
            averageCelsius={state.average_celsius}
            stopsWhenCool={stopsWhenCool}
          />
          <label className="flex-row items-center gap-2.5">
            <input
              type="checkbox"
              checked={stopsWhenCool}
              onChange={(event) => {
                setStopsWhenCool(event.target.checked);
                action.clear();
              }}
            />
            Stop the fan below the first point
          </label>
          <p className="text-sm text-muted-foreground">
            {stopsWhenCool && (
              <>
                The fan starts at the first point, and stops again {state.stop_margin_celsius} °C
                below it.{' '}
              </>
            )}
            Below {state.lowest_turning_percent}% the fan stands still, because it cannot turn that
            slowly. Whatever the curve says, the fan runs at full speed when the card reaches{' '}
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
                setStopsWhenCool(true);
              }}
            >
              Back to default
            </Button>
            {plan.control === 'curve' && (
              <Button
                aria-disabled={action.isBusy}
                onClick={() => {
                  apply({ ...plan, control: 'card' }, 'The card controls its fan');
                }}
              >
                Let the card control it
              </Button>
            )}
            <span role="status">{action.message}</span>
          </div>
        </form>
      </CardPanel>
    </Section>
  );
}
