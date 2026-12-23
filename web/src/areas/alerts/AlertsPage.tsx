import type { ReactNode } from 'react';

import { useLocation } from 'react-router';

import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { useResource } from '../../lib/useResource';
import { AlertHistory } from './AlertHistory';
import { fetchSetup } from './api';
import type { Setup } from './api';
import { DiscordAppForm } from './DiscordAppForm';
import { DiscordForm } from './DiscordForm';
import { DiscordReturn } from './DiscordReturn';
import { EmailForm } from './EmailForm';
import { RulesForm } from './RulesForm';

const REFRESH_MS = 10_000;

function titleFor(setup: Setup | null): string {
  if (setup === null) {
    return 'Alerts';
  }

  let messages = setup.discord_app;
  if (messages?.recipient === null) {
    messages = null;
  }
  const channels = [
    { name: 'Discord message', state: messages },
    { name: 'Discord webhook', state: setup.discord },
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
  const { pathname } = useLocation();
  if (pathname === '/alerts/discord') {
    return <DiscordReturn />;
  }

  return <AlertsOverview />;
}

function AlertsOverview(): ReactNode {
  const setup = useResource(fetchSetup, REFRESH_MS);

  return (
    <>
      <PageTitle area="Alerts">{titleFor(setup.data)}</PageTitle>
      <ResourceView resource={setup}>
        {(loaded) => (
          <div className="alert-forms">
            <div className="alert-column">
              <DiscordAppForm saved={loaded.discord_app} onChanged={setup.reload} />
              <RulesForm setup={loaded} onChanged={setup.reload} />
            </div>
            <div className="alert-column">
              <DiscordForm saved={loaded.discord} onChanged={setup.reload} />
              <EmailForm saved={loaded.email} onChanged={setup.reload} />
            </div>
          </div>
        )}
      </ResourceView>
      <AlertHistory />
    </>
  );
}
