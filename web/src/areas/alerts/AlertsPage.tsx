import type { ReactNode } from 'react';

import { useLocation } from 'react-router';

import { PageTitle } from '../../components/PageTitle';
import { CardSkeleton } from '../../components/Skeleton';
import { ResourceView } from '../../components/ResourceView';
import { Section } from '../../components/Section';
import { isLoading, useResource } from '../../lib/useResource';
import { AlertHistory } from './AlertHistory';
import { fetchSetup } from './api';
import type { Setup } from './api';
import { DiscordAppRow } from './DiscordAppForm';
import { DiscordRow } from './DiscordForm';
import { DiscordReturn } from './DiscordReturn';
import { EmailRow } from './EmailForm';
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
      <PageTitle area="Alerts" isLoading={isLoading(setup)}>{titleFor(setup.data)}</PageTitle>
      <ResourceView
        resource={setup}
        name="setup"
        skeleton={
          <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,400px),1fr))] items-start gap-4">
            <CardSkeleton className="h-70" />
            <CardSkeleton hasRows={false} className="h-140" />
          </div>
        }
      >
        {(loaded) => (
          <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,400px),1fr))] items-start gap-4">
            <Section title="Ways to send" description="Alerts go to every one that is on.">
              <ul>
                <DiscordAppRow saved={loaded.discord_app} onChanged={setup.reload} />
                <DiscordRow saved={loaded.discord} onChanged={setup.reload} />
                <EmailRow saved={loaded.email} onChanged={setup.reload} />
              </ul>
            </Section>
            <RulesForm setup={loaded} onChanged={setup.reload} />
          </div>
        )}
      </ResourceView>
      <AlertHistory />
    </>
  );
}
