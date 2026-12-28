import type { ReactNode } from 'react';

import { Notice } from '../../components/Notice';
import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { CardSkeleton } from '../../components/Skeleton';
import { useLive } from '../../lib/useLive';
import { isLoading } from '../../lib/useResource';
import { stateSchema } from './api';
import type { GraphicsState } from './api';
import { CardValues } from './CardValues';
import { FanCurveForm } from './FanCurveForm';
import { HistorySection } from './HistorySection';
import { ProgramsSection } from './ProgramsSection';

function titleFor(state: GraphicsState | null): string {
  if (state === null) {
    return 'Graphics card';
  }
  if (state.problem !== null) {
    return 'The graphics card cannot be read';
  }
  if (state.card === null) {
    return 'No supported graphics card was found';
  }
  if (!state.card.has_fan_control) {
    return state.card.name;
  }
  if (state.is_controlling) {
    return `${state.card.name}. The fan follows your curve`;
  }

  return `${state.card.name}. The card controls its fan`;
}

function Situation({ state }: { state: GraphicsState }): ReactNode {
  return (
    <>
      {state.problem !== null && (
        <Notice title="The graphics card cannot be read">
          <p>{state.problem}</p>
        </Notice>
      )}
      {state.card === null && state.problem === null && (
        <Notice variant="info">
          <p>homepanel supports NVIDIA cards that use NVIDIA&apos;s own driver.</p>
        </Notice>
      )}
      {state.fault !== null && (
        <Notice title="The fan does not follow your settings">
          <p>{state.fault}</p>
        </Notice>
      )}
      <CardValues state={state} />
    </>
  );
}

export function GraphicsPage(): ReactNode {
  const live = useLive(stateSchema, '/graphics/live');
  const state = live.data;
  const hasFanControl = state?.card?.has_fan_control === true;

  return (
    <>
      <PageTitle area="Graphics card" isLoading={isLoading(live)}>
        {titleFor(state)}
      </PageTitle>
      <section className="flex flex-col gap-4" aria-label="Right now">
        <ResourceView
          resource={live}
          name="values"
          skeleton={
            <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,150px),1fr))] gap-4 max-sm:gap-3">
              <CardSkeleton hasRows={false} className="min-h-30" />
              <CardSkeleton hasRows={false} className="min-h-30" />
              <CardSkeleton hasRows={false} className="min-h-30" />
              <CardSkeleton hasRows={false} className="min-h-30" />
            </div>
          }
        >
          {(loaded) => <Situation state={loaded} />}
        </ResourceView>
      </section>
      <HistorySection memoryBytes={state?.reading?.memory_total_bytes ?? null} />
      {isLoading(live) && <CardSkeleton hasRows={false} className="h-130" />}
      {state !== null && hasFanControl && <FanCurveForm state={state} />}
      {state?.card != null && <ProgramsSection programs={state.programs} />}
    </>
  );
}
