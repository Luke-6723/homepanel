import { Plus, Smartphone, Unplug } from 'lucide-react';
import { useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { EmptyState } from '../../components/EmptyState';
import { FormDialog } from '../../components/FormDialog';
import { Section } from '../../components/Section';
import { Time } from '../../components/Time';
import { Badge } from '../../components/ui/badge';
import { Button } from '../../components/ui/button';
import { ActionMenu, MenuItem } from '../../components/ui/menu';
import { Table, TableCell, TableHead, TableRow, TableRowHead } from '../../components/ui/table';
import { NewDeviceDialog } from './NewDeviceDialog';
import { addDevice, revokeDevice } from './api';
import type { Device } from './api';
import { useChange } from './useChange';

interface DevicesProps {
  devices: Device[];
  onChange: () => void;
}

interface AddedDevice {
  name: string;
  config: string;
}

function LastContact({ device }: { device: Device }): ReactNode {
  if (device.last_contact === null) {
    return <>Never</>;
  }

  return (
    <>
      {device.is_connected && <Badge variant="success">Connected</Badge>}
      <span className="block">
        <Time at={device.last_contact} />
      </span>
    </>
  );
}

function DeviceRow({ device, onRevoke }: { device: Device; onRevoke: () => void }): ReactNode {
  return (
    <TableRow>
      <TableRowHead>
        {device.name}
        <span className="block font-normal text-muted-foreground">{device.addresses[0]}</span>
        {device.has_old_endpoint && (
          <>
            <Badge variant="warning">Old address</Badge>
            <span className="block font-normal text-muted-foreground">
              It still uses the earlier public address or port. Revoke it and add it again.
            </span>
          </>
        )}
      </TableRowHead>
      <TableCell>
        <LastContact device={device} />
      </TableCell>
      <TableCell className="text-right">
        <ActionMenu label={`Actions for ${device.name}`}>
          <MenuItem variant="destructive" onClick={onRevoke}>
            <Unplug />
            Revoke
          </MenuItem>
        </ActionMenu>
      </TableCell>
    </TableRow>
  );
}

interface AddDeviceDialogProps {
  onAdded: (device: AddedDevice) => void;
  onClose: () => void;
}

function AddDeviceDialog({ onAdded, onClose }: AddDeviceDialogProps): ReactNode {
  const [name, setName] = useState('');
  const [usesDns, setUsesDns] = useState(false);
  const { isBusy, error, run } = useChange();

  const add = (): void => {
    run(async () => {
      const config = await addDevice(name, usesDns);
      onAdded({ name: name.trim(), config });
    });
  };

  return (
    <FormDialog
      title="Add a device"
      action="Add device"
      error={error}
      isBusy={isBusy}
      onSubmit={add}
      onClose={onClose}
    >
      <label>
        Name
        <input
          name="device"
          required
          maxLength={40}
          autoComplete="off"
          placeholder="My phone"
          value={name}
          onChange={(event) => {
            setName(event.target.value);
          }}
        />
      </label>
      <label className="choice">
        <input
          type="checkbox"
          checked={usesDns}
          onChange={(event) => {
            setUsesDns(event.target.checked);
          }}
        />
        Use this server for DNS
      </label>
      <p className="text-sm text-muted-foreground">
        For a server that runs its own DNS, so that names which only it knows work on the device.
      </p>
    </FormDialog>
  );
}

export function Devices({ devices, onChange }: DevicesProps): ReactNode {
  const [added, setAdded] = useState<AddedDevice | null>(null);
  const [revoking, setRevoking] = useState<Device | null>(null);
  const [isAdding, setIsAdding] = useState(false);
  const [message, setMessage] = useState('');
  const heading = useRef<HTMLHeadingElement>(null);

  const revoke = async (device: Device): Promise<void> => {
    try {
      await revokeDevice(device.id);
    } finally {
      onChange();
    }
    setMessage(`${device.name} can no longer connect.`);
  };

  return (
    <>
      <Section
        title="Devices"
        headingRef={heading}
        status={message}
        action={
          <Button
            variant="default"
            onClick={() => {
              setMessage('');
              setIsAdding(true);
            }}
          >
            <Plus />
            Add device
          </Button>
        }
      >
        {devices.length === 0 && (
          <EmptyState Icon={Smartphone}>No devices yet. Add your phone or laptop.</EmptyState>
        )}
        {devices.length > 0 && (
          <Table>
            <thead>
              <tr>
                <TableHead>Device</TableHead>
                <TableHead>Last contact</TableHead>
                <TableHead className="w-16">
                  <span className="visually-hidden">Actions</span>
                </TableHead>
              </tr>
            </thead>
            <tbody>
              {devices.map((device) => (
                <DeviceRow
                  key={device.id}
                  device={device}
                  onRevoke={() => {
                    setMessage('');
                    setRevoking(device);
                  }}
                />
              ))}
            </tbody>
          </Table>
        )}
      </Section>
      {isAdding && (
        <AddDeviceDialog
          onAdded={(device) => {
            setIsAdding(false);
            setAdded(device);
            onChange();
          }}
          onClose={() => {
            setIsAdding(false);
          }}
        />
      )}
      {added !== null && (
        <NewDeviceDialog
          name={added.name}
          config={added.config}
          onClose={() => {
            setAdded(null);
          }}
        />
      )}
      {revoking !== null && (
        <ConfirmDialog
          title={`Revoke ${revoking.name}?`}
          action="Revoke device"
          onConfirm={() => revoke(revoking)}
          onClose={() => {
            setRevoking(null);
            heading.current?.focus();
          }}
        >
          <p>
            It is disconnected at once and cannot connect again. To let it back in, add it as a new
            device.
          </p>
        </ConfirmDialog>
      )}
    </>
  );
}
