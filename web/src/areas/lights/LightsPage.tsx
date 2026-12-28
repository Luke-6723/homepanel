import { useId } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Notice } from '../../components/Notice';
import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { Section } from '../../components/Section';
import { CardSkeleton } from '../../components/Skeleton';
import { Button } from '../../components/ui/button';
import { CardPanel } from '../../components/ui/card';
import { isLoading, useResource } from '../../lib/useResource';
import { fetchLights } from './api';
import type { Choice, LightsState } from './api';
import { useChoice } from './useChoice';
import type { ChoiceState } from './useChoice';

const effects: { value: Choice['effect']; name: string }[] = [
  { value: 'steady', name: 'Steady' },
  { value: 'breathing', name: 'Breathing' },
  { value: 'flashing', name: 'Flashing' },
  { value: 'color_cycle', name: 'Color cycle' },
];

const colors = [
  { value: '#ff5a1f', name: 'Orange' },
  { value: '#ff2020', name: 'Red' },
  { value: '#ffffff', name: 'White' },
  { value: '#22d06a', name: 'Green' },
  { value: '#2f6bff', name: 'Blue' },
  { value: '#a13dff', name: 'Purple' },
];

/** What turning the lights on gives when nothing was chosen before. */
const firstChoice: Choice = {
  is_on: true,
  effect: 'steady',
  color: '#ff5a1f',
  brightness_percent: 100,
};

function titleFor(choice: Choice | null): string {
  if (choice === null) {
    return 'The mainboard controls the lights';
  }
  if (!choice.is_on) {
    return 'The lights are off';
  }
  const effect = effects.find(({ value }) => value === choice.effect)?.name ?? '';

  return `The lights are on: ${effect.toLowerCase()}`;
}

interface PressButtonProps {
  isPressed: boolean;
  onPress: () => void;
  children: ReactNode;
}

function PressButton({ isPressed, onPress, children }: PressButtonProps): ReactNode {
  return (
    <Button
      aria-pressed={isPressed}
      onClick={onPress}
      {...(isPressed && { variant: 'default' as const })}
    >
      {children}
    </Button>
  );
}

function Dot({ choice }: { choice: Choice | null }): ReactNode {
  const hasColor = choice?.is_on === true && choice.effect !== 'color_cycle';

  return (
    <svg viewBox="0 0 16 16" className="light-dot" aria-hidden="true">
      <circle cx="8" cy="8" r="7" className="light-dot-off" />
      {hasColor && (
        <circle
          cx="8"
          cy="8"
          r="7"
          fill={choice.color}
          fillOpacity={choice.brightness_percent / 100}
        />
      )}
    </svg>
  );
}

interface ControlsProps {
  state: LightsState;
  choiceState: ChoiceState;
}

function Controls({ state, choiceState }: ControlsProps): ReactNode {
  const { error, change, changeSoon } = choiceState;
  const choice = choiceState.choice ?? state.choice;
  const colorHeading = useId();
  const effectHeading = useId();
  const current = choice ?? firstChoice;
  const turnedOn = { ...current, is_on: true };

  return (
    <>
      {state.fault !== null && choiceState.choice === null && (
        <Notice title="The lights do not follow your choice">
          <p>When the server started, {state.fault}. Choose again to try once more.</p>
        </Notice>
      )}
      {error !== null && <ErrorNotice error={error} />}
      <Section
        title="Mainboard"
        description="Its own lights and what is plugged into its light header. All have the same color."
        action={
          <div role="group" aria-label="Lights" className="flex items-center gap-2">
            <Dot choice={choice} />
            <PressButton
              isPressed={choice?.is_on === false}
              onPress={() => {
                change({ ...current, is_on: false });
              }}
            >
              Off
            </PressButton>
            <PressButton
              isPressed={choice?.is_on === true}
              onPress={() => {
                change(turnedOn);
              }}
            >
              On
            </PressButton>
          </div>
        }
      >
        <CardPanel className="flex flex-col gap-5">
          <div role="group" aria-labelledby={effectHeading}>
            <h3 id={effectHeading} className="mb-2 text-sm font-medium">
              Effect
            </h3>
            <div className="flex flex-wrap gap-2">
              {effects.map(({ value, name }) => (
                <PressButton
                  key={value}
                  isPressed={choice?.effect === value}
                  onPress={() => {
                    change({ ...turnedOn, effect: value });
                  }}
                >
                  {name}
                </PressButton>
              ))}
            </div>
          </div>
          {current.effect === 'color_cycle' && (
            <p className="text-sm text-muted-foreground">
              The mainboard goes through all colors by itself, at full brightness.
            </p>
          )}
          {current.effect !== 'color_cycle' && (
            <>
              <div role="group" aria-labelledby={colorHeading}>
                <h3 id={colorHeading} className="mb-2 text-sm font-medium">
                  Color
                </h3>
                <div className="flex flex-wrap items-center gap-3">
                  {colors.map(({ value, name }) => (
                    <Button
                      key={value}
                      size="icon"
                      className="light-color size-9 rounded-full"
                      aria-label={name}
                      aria-pressed={choice?.color === value}
                      onClick={() => {
                        change({ ...turnedOn, color: value });
                      }}
                    >
                      <svg viewBox="0 0 24 24" aria-hidden="true">
                        <circle cx="12" cy="12" r="12" fill={value} />
                      </svg>
                    </Button>
                  ))}
                  <label className="flex-row items-center gap-2.5">
                    <input
                      type="color"
                      className="light-custom"
                      value={current.color}
                      onChange={(event) => {
                        changeSoon({ ...turnedOn, color: event.target.value });
                      }}
                    />
                    Your own
                  </label>
                </div>
              </div>
              <label className="flex-row flex-wrap items-center gap-3">
                Brightness
                <input
                  type="range"
                  className="light-brightness"
                  min={state.min_brightness_percent}
                  max={100}
                  step={5}
                  value={current.brightness_percent}
                  onChange={(event) => {
                    changeSoon({ ...turnedOn, brightness_percent: event.target.valueAsNumber });
                  }}
                />
                <span className="w-11 font-normal tabular-nums">
                  {current.brightness_percent}%
                </span>
              </label>
            </>
          )}
          <p className="text-sm text-muted-foreground">
            Your choice is set again whenever the server starts.
          </p>
        </CardPanel>
      </Section>
    </>
  );
}

function titleOf(state: LightsState | null, chosen: Choice | null): string {
  if (state === null) {
    return 'Lights';
  }
  if (!state.has_controller) {
    return 'No supported light controller was found';
  }

  return titleFor(chosen ?? state.choice);
}

export function LightsPage(): ReactNode {
  const lights = useResource(fetchLights);
  const choiceState = useChoice();

  return (
    <>
      <PageTitle area="Lights" isLoading={isLoading(lights)}>
        {titleOf(lights.data, choiceState.choice)}
      </PageTitle>
      <ResourceView
        resource={lights}
        name="lights"
        skeleton={<CardSkeleton hasRows={false} className="h-90" />}
      >
        {(state) => (
          <>
            {!state.has_controller && (
              <Notice variant="info">
                <p>homepanel supports the Aura controller of some ASUS mainboards.</p>
              </Notice>
            )}
            {state.has_controller && <Controls state={state} choiceState={choiceState} />}
          </>
        )}
      </ResourceView>
    </>
  );
}
