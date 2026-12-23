import { useRef, useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { Time } from '../../components/Time';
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
      {device.is_connected && <span className="tag">Connected</span>}
      <span className="line">
        <Time at={device.last_contact} />
      </span>
    </>
  );
}

function DeviceRow({ device, onRevoke }: { device: Device; onRevoke: () => void }): ReactNode {
  return (
    <tr>
      <th scope="row">
        {device.name}
        <span className="secondary line">{device.addresses[0]}</span>
        {device.has_old_endpoint && (
          <>
            <span className="tag warning">Old address</span>
            <span className="secondary line">
              It still uses the earlier public address or port. Revoke it and add it again.
            </span>
          </>
        )}
      </th>
      <td>
        <LastContact device={device} />
      </td>
      <td className="action">
        <button type="button" aria-label={`Revoke ${device.name}`} onClick={onRevoke}>
          Revoke
        </button>
      </td>
    </tr>
  );
}

function AddDeviceForm({ onAdded }: { onAdded: (device: AddedDevice) => void }): ReactNode {
  const [name, setName] = useState('');
  const [usesDns, setUsesDns] = useState(false);
  const { isBusy, error, run } = useChange();

  const add = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    run(async () => {
      const config = await addDevice(name, usesDns);
      onAdded({ name: name.trim(), config });
      setName('');
    });
  };

  return (
    <form className="panel" onSubmit={add}>
      <h2>Add a device</h2>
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
      <p className="secondary">
        For a server that runs its own DNS, so that names which only it knows work on the device.
      </p>
      {error !== null && <ErrorNotice error={error} />}
      <div className="row">
        <button type="submit" className="primary" aria-disabled={isBusy}>
          Add device
        </button>
        <span role="status">{isBusy && 'Adding'}</span>
      </div>
    </form>
  );
}

export function Devices({ devices, onChange }: DevicesProps): ReactNode {
  const [added, setAdded] = useState<AddedDevice | null>(null);
  const [revoking, setRevoking] = useState<Device | null>(null);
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
      <section>
        <h2 ref={heading} tabIndex={-1}>
          Devices
        </h2>
        <p role="status">{message}</p>
        {devices.length === 0 && (
          <p className="secondary">No devices yet. Add your phone or laptop below.</p>
        )}
        {devices.length > 0 && (
          <table>
            <thead>
              <tr>
                <th scope="col">Device</th>
                <th scope="col">Last contact</th>
                <th scope="col">Action</th>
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
          </table>
        )}
      </section>
      <AddDeviceForm
        onAdded={(device) => {
          setMessage('');
          setAdded(device);
          onChange();
        }}
      />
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
