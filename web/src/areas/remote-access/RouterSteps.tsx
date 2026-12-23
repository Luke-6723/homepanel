import type { ReactNode } from 'react';

import type { Setup } from './api';

interface RouterStepsProps {
  setup: Setup;
  serverAddress: string | null;
}

function ContactStatus({ setup }: { setup: Setup }): ReactNode {
  const hasContact = setup.devices.some((device) => device.last_contact !== null);
  if (hasContact) {
    return (
      <p>
        <span className="tag">Working</span> A device has reached this server.
      </p>
    );
  }

  return (
    <p>
      <span className="tag warning">No contact yet</span> No device has reached this server. If one
      is turned on and away from home and this stays, check the port forward and the public address.
    </p>
  );
}

export function RouterSteps({ setup, serverAddress }: RouterStepsProps): ReactNode {
  const port = String(setup.endpoint.port);

  return (
    <section className="router-steps">
      <h2>Router</h2>
      <p>
        On your router, forward <strong>UDP port {port}</strong> to{' '}
        <strong>{serverAddress ?? 'this server'}</strong>, port {port}.
      </p>
      <ContactStatus setup={setup} />
    </section>
  );
}
