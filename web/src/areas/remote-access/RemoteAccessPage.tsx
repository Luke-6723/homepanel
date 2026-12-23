import { Power, PowerOff } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { PageTitle } from '../../components/PageTitle';
import { CardSkeleton } from '../../components/Skeleton';
import { ResourceView } from '../../components/ResourceView';
import { Button } from '../../components/ui/button';
import { Table, TableCell, TableHead, TableRow, TableRowHead } from '../../components/ui/table';
import { Section } from '../../components/Section';
import { Badge } from '../../components/ui/badge';
import { Card } from '../../components/ui/card';
import { countOf } from '../../lib/format';
import { isLoading, useResource } from '../../lib/useResource';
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
    <Section
      title="Other WireGuard interfaces"
      description="Not managed by homepanel, which never changes them."
    >
      <Table>
        <thead>
          <tr>
            <TableHead>Name</TableHead>
            <TableHead>State</TableHead>
          </tr>
        </thead>
        <tbody>
          {overview.unmanaged.map((other) => (
            <TableRow key={other.name}>
              <TableRowHead>{other.name}</TableRowHead>
              <TableCell>
                {other.is_up && <Badge variant="success">Up</Badge>}
                {!other.is_up && <Badge>Not up</Badge>}
              </TableCell>
            </TableRow>
          ))}
        </tbody>
      </Table>
    </Section>
  );
}

function FirstSetup({ overview, onChange }: PartProps): ReactNode {
  if (!overview.is_software_installed) {
    return (
      <Card className="p-5">
        <InstallSoftware software="wireguard" onInstalled={onChange} />
      </Card>
    );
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
    <div className="flex flex-col items-end gap-2">
      {error !== null && <ErrorNotice error={error} />}
      {setup.state === 'turned_off' && (
        <Button variant="default" aria-disabled={isBusy} onClick={turnOn}>
          <Power />
          Turn on
        </Button>
      )}
      {setup.state !== 'turned_off' && (
        <Button
          onClick={() => {
            setIsConfirming(true);
          }}
        >
          <PowerOff />
          Turn off
        </Button>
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
    </div>
  );
}

function Managed({ overview, setup, onChange }: PartProps & { setup: Setup }): ReactNode {
  return (
    <>
      <p className="text-sm text-muted-foreground">{reach}</p>
      <Notices setup={setup} onChange={onChange} />
      <Devices devices={setup.devices} onChange={onChange} />
      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,380px),1fr))] items-start gap-4">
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
          <p className="text-sm text-muted-foreground">
            Devices keep the address and port they were added with. After a change, add them again.
          </p>
        </EndpointForm>
      </div>
    </>
  );
}

export function RemoteAccessPage(): ReactNode {
  const overview = useResource(fetchOverview, REFRESH_MS);
  const setup = overview.data?.setup ?? null;

  return (
    <>
      <PageTitle
        area="Remote access"
        isLoading={isLoading(overview)}
        action={setup !== null && <PowerSwitch setup={setup} onChange={overview.reload} />}
      >
        {describe(overview.data)}
      </PageTitle>
      <ResourceView
        resource={overview}
        name="setup"
        skeleton={
          <>
            <CardSkeleton hasRows={false} className="h-90" />
            <CardSkeleton />
          </>
        }
      >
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
