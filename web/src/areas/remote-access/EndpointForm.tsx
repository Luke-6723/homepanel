import { useState } from 'react';
import type { ReactNode } from 'react';

import { FormCard } from '../../components/FormCard';
import { Button } from '../../components/ui/button';
import { findPublicAddress } from './api';
import type { Endpoint } from './api';
import { useChange } from './useChange';

interface EndpointFormProps {
  title: string;
  action: string;
  initial: Endpoint;
  /** Shown under the fields. */
  children?: ReactNode;
  onSave: (endpoint: Endpoint) => Promise<void>;
}

export function EndpointForm(props: EndpointFormProps): ReactNode {
  const { title, action, initial, children, onSave } = props;
  const [host, setHost] = useState(initial.host);
  const [port, setPort] = useState(String(initial.port));
  const [message, setMessage] = useState('');
  const { isBusy, error, run } = useChange();
  let status = message;
  if (isBusy) {
    status = 'Working';
  }

  const find = (): void => {
    setMessage('');
    run(async () => {
      setHost(await findPublicAddress());
      setMessage('Found. Save to use it.');
    });
  };

  const save = (): void => {
    setMessage('');
    run(async () => {
      await onSave({ host: host.trim(), port: Number(port) });
      setMessage('Saved');
    });
  };

  return (
    <FormCard
      title={title}
      action={action}
      error={error}
      isBusy={isBusy}
      status={status}
      onSubmit={save}
    >
      <label>
        Public address
        <input
          name="host"
          required
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          placeholder="vpn.example.com"
          aria-describedby="host-help"
          value={host}
          onChange={(event) => {
            setHost(event.target.value);
            setMessage('');
          }}
        />
      </label>
      <p id="host-help" className="text-sm text-muted-foreground">
        The address of your internet connection, or a name that leads to it. Use a name if your
        provider changes the address now and then.
      </p>
      <Button className="self-start" aria-disabled={isBusy} onClick={find}>
        Find the address
      </Button>
      <p className="text-sm text-muted-foreground">
        This makes the server ask api.ipify.org, which then sees your public address.
      </p>
      <label>
        Port (UDP)
        <input
          name="port"
          type="number"
          inputMode="numeric"
          min={1}
          max={65535}
          step={1}
          required
          value={port}
          onChange={(event) => {
            setPort(event.target.value);
            setMessage('');
          }}
        />
      </label>
      {children}
    </FormCard>
  );
}
