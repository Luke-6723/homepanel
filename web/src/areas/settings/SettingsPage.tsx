import type { ReactNode } from 'react';

import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { fetchSettings } from '../../lib/api';
import { useResource } from '../../lib/useResource';
import { ActiveSessions } from './ActiveSessions';
import { IdleTimeForm } from './IdleTimeForm';
import { ThemeForm } from './ThemeForm';

export function SettingsPage(): ReactNode {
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
      <ActiveSessions />
    </>
  );
}
