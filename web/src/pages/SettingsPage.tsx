import type { ReactNode } from 'react';

import { PageTitle } from '../components/PageTitle';
import { ResourceView } from '../components/ResourceView';
import { fetchSettings } from '../lib/api';
import { useResource } from '../lib/useResource';
import { ActiveSessions } from './settings/ActiveSessions';
import { IdleTimeForm } from './settings/IdleTimeForm';
import { ThemeForm } from './settings/ThemeForm';

export function SettingsPage({ onSignedOut }: { onSignedOut: () => void }): ReactNode {
  const settings = useResource(fetchSettings);

  return (
    <>
      <PageTitle area="Settings">Settings</PageTitle>
      <ResourceView resource={settings}>
        {(loaded) => (
          <div className="forms">
            <ThemeForm savedTheme={loaded.theme} />
            <IdleTimeForm savedHours={loaded.session_idle_hours} />
          </div>
        )}
      </ResourceView>
      <ActiveSessions onSignedOut={onSignedOut} />
    </>
  );
}
