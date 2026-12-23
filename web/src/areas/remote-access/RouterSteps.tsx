import type { ReactNode } from 'react';

import type { Setup } from './api';
import { Section } from '../../components/Section';
import { Badge } from '../../components/ui/badge';
import { CardPanel } from '../../components/ui/card';

interface RouterStepsProps {
  setup: Setup;
  serverAddress: string | null;
}

function ContactStatus({ setup }: { setup: Setup }): ReactNode {
  const hasContact = setup.devices.some((device) => device.last_contact !== null);
  if (hasContact) {
    return (
      <p>
        <Badge variant="success">Working</Badge> A device has reached this server.
      </p>
    );
  }

  return (
    <p>
      <Badge variant="warning">No contact yet</Badge> No device has reached this server. If one
      is turned on and away from home and this stays, check the port forward and the public address.
    </p>
  );
}

export function RouterSteps({ setup, serverAddress }: RouterStepsProps): ReactNode {
  const port = String(setup.endpoint.port);

  return (
    <Section title="Router" description="What must reach this server from the internet.">
      <CardPanel className="flex flex-col gap-3 text-sm">
        <p>
          On your router, forward <strong>UDP port {port}</strong> to{' '}
          <strong>{serverAddress ?? 'this server'}</strong>, port {port}.
        </p>
        <ContactStatus setup={setup} />
      </CardPanel>
    </Section>
  );
}
