import type { ReactNode } from 'react';

import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { useResource } from '../../lib/useResource';
import { AlertHistory } from './AlertHistory';
import { fetchSetup } from './api';
import type { Setup } from './api';
import { DiscordForm } from './DiscordForm';
import { EmailForm } from './EmailForm';
import { RulesForm } from './RulesForm';

const REFRESH_MS = 10_000;

function titleFor(setup: Setup | null): string {
  if (setup === null) {
    return 'Alerts';
  }

  const channels = [
    { name: 'Discord', state: setup.discord },
    { name: 'email', state: setup.email },
  ].filter((channel) => channel.state !== null);
  const failing = channels.filter((channel) => channel.state?.failure != null);
  const join = (list: typeof channels): string => list.map(({ name }) => name).join(' and ');

  if (channels.length === 0) {
    return 'Alerts are not set up';
  }
  if (failing.length > 0) {
    return `Alerts by ${join(failing)} do not arrive`;
  }
  return `Alerts are sent by ${join(channels)}`;
}

export function AlertsPage(): ReactNode {
  const setup = useResource(fetchSetup, REFRESH_MS);

  return (
    <>
      <PageTitle area="Alerts">{titleFor(setup.data)}</PageTitle>
      <ResourceView resource={setup}>
        {(loaded) => (
          <div className="alert-forms">
            <DiscordForm saved={loaded.discord} onChanged={setup.reload} />
            <EmailForm saved={loaded.email} onChanged={setup.reload} />
            <RulesForm setup={loaded} onChanged={setup.reload} />
          </div>
        )}
      </ResourceView>
      <AlertHistory />
    </>
  );
}
