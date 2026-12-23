import type { ReactNode } from 'react';

import { PageTitle } from '../../components/PageTitle';
import { CardSkeleton } from '../../components/Skeleton';
import { ResourceView } from '../../components/ResourceView';
import { fetchSettings } from '../../lib/api';
import { useResource } from '../../lib/useResource';
import { ActiveSessions } from './ActiveSessions';
import { IdleTimeForm } from './IdleTimeForm';
import { RetentionForm } from './RetentionForm';
import { ThemeForm } from './ThemeForm';

export function SettingsPage(): ReactNode {
  const settings = useResource(fetchSettings);

  return (
    <>
      <PageTitle area="Settings">Settings</PageTitle>
      <ResourceView
        resource={settings}
        name="settings"
        skeleton={
          <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,280px),1fr))] gap-4">
            <CardSkeleton hasRows={false} className="min-h-62" />
            <CardSkeleton hasRows={false} className="min-h-62" />
            <CardSkeleton hasRows={false} className="min-h-62" />
          </div>
        }
      >
        {(loaded) => (
          <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,280px),1fr))] gap-4">
            <ThemeForm savedTheme={loaded.theme} />
            <IdleTimeForm savedHours={loaded.session_idle_hours} />
            <RetentionForm />
          </div>
        )}
      </ResourceView>
      <ActiveSessions />
    </>
  );
}
