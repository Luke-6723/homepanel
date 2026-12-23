import { useState } from 'react';
import type { ReactNode } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { countOf } from '../../lib/format';
import { useResource } from '../../lib/useResource';
import { InstallSoftware } from '../updates/InstallSoftware';
import { Devices } from './Devices';
import { EndpointForm } from './EndpointForm';
import { Notices } from './Notices';
import { RouterSteps } from './RouterSteps';
import { changeEndpoint, fetchOverview, setEnabled, setUp } from './api';
import type { Overview, Setup } from './api';
import { useChange } from './useChange';

const REFRESH_MS = 5000;

const reach = 'Devices reach this server only, not the rest of your network or the internet.';

const stateTitles: Record<Exclude<Setup['state'], 'up'>, string> = {
  turned_off: 'Remote access is off',
  starting: 'Remote access is starting',
  down: 'Remote access is not working',
};

function describe(overview: Overview | null): string {
  if (overview === null) {
    return 'Remote access';
  }
  const { setup } = overview;
  if (setup === null) {
    return 'Remote access is not set up';
  }
  if (setup.state !== 'up') {
    return stateTitles[setup.state];
  }

  const connected = setup.devices.filter((device) => device.is_connected).length;
  if (connected === 0) {
    return 'Remote access is on';
  }
  return `${countOf(connected, 'device', 'devices')} connected`;
}

interface PartProps {
  overview: Overview;
  onChange: () => void;
}

function OtherInterfaces({ overview }: { overview: Overview }): ReactNode {
  if (overview.unmanaged.length === 0) {
    return null;
  }

  return (
    <section>
      <h2>Other WireGuard interfaces</h2>
      <p className="secondary">Not managed by homepanel, which never changes them.</p>
      <table>
        <thead>
          <tr>
            <th scope="col">Name</th>
            <th scope="col">State</th>
          </tr>
        </thead>
        <tbody>
          {overview.unmanaged.map((other) => (
            <tr key={other.name}>
              <th scope="row">{other.name}</th>
              <td>
                {other.is_up && 'Up'}
                {!other.is_up && 'Not up'}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

function FirstSetup({ overview, onChange }: PartProps): ReactNode {
  if (!overview.is_software_installed) {
    return <InstallSoftware software="wireguard" onInstalled={onChange} />;
  }

  return (
    <>
      <p>Connect your phone or laptop to this server from anywhere, with WireGuard. {reach}</p>
      <EndpointForm
        title="Set up remote access"
        action="Set up"
        initial={{ host: '', port: overview.suggested_port }}
        onSave={async (endpoint) => {
          await setUp(endpoint);
          onChange();
        }}
      />
    </>
  );
}

function PowerSwitch({ setup, onChange }: { setup: Setup; onChange: () => void }): ReactNode {
  const [isConfirming, setIsConfirming] = useState(false);
  const { isBusy, error, run } = useChange();

  const turnOn = (): void => {
    run(async () => {
      await setEnabled(true).finally(onChange);
    });
  };

  return (
    <section className="router-steps">
      <h2>On or off</h2>
      {error !== null && <ErrorNotice error={error} />}
      {setup.state === 'turned_off' && (
        <button type="button" className="primary fit" aria-disabled={isBusy} onClick={turnOn}>
          Turn on
        </button>
      )}
      {setup.state !== 'turned_off' && (
        <button
          type="button"
          className="fit"
          onClick={() => {
            setIsConfirming(true);
          }}
        >
          Turn off
        </button>
      )}
      {isConfirming && (
        <ConfirmDialog
          title="Turn off remote access?"
          action="Turn off"
          onConfirm={async () => {
            await setEnabled(false).finally(onChange);
          }}
          onClose={() => {
            setIsConfirming(false);
          }}
        >
          <p>
            Every device is disconnected, and it stays off after a restart. If you are connected
            through it now, you lose this page. The devices stay in the list.
          </p>
        </ConfirmDialog>
      )}
    </section>
  );
}

function Managed({ overview, setup, onChange }: PartProps & { setup: Setup }): ReactNode {
  return (
    <>
      <p>{reach}</p>
      <Notices setup={setup} onChange={onChange} />
      <Devices devices={setup.devices} onChange={onChange} />
      <RouterSteps setup={setup} serverAddress={overview.server_address} />
      <EndpointForm
        title="Address and port"
        action="Save"
        initial={setup.endpoint}
        onSave={async (endpoint) => {
          await changeEndpoint(endpoint);
          onChange();
        }}
      >
        <p className="secondary">
          Devices keep the address and port they were added with. After a change, add them again.
        </p>
      </EndpointForm>
      <PowerSwitch setup={setup} onChange={onChange} />
    </>
  );
}

export function RemoteAccessPage(): ReactNode {
  const overview = useResource(fetchOverview, REFRESH_MS);

  return (
    <>
      <PageTitle area="Remote access">{describe(overview.data)}</PageTitle>
      <ResourceView resource={overview}>
        {(loaded) => (
          <>
            {loaded.setup === null && <FirstSetup overview={loaded} onChange={overview.reload} />}
            {loaded.setup !== null && (
              <Managed overview={loaded} setup={loaded.setup} onChange={overview.reload} />
            )}
            <OtherInterfaces overview={loaded} />
          </>
        )}
      </ResourceView>
    </>
  );
}
