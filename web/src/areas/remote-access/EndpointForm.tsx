import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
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

  const find = (): void => {
    setMessage('');
    run(async () => {
      setHost(await findPublicAddress());
      setMessage('Found. Save to use it.');
    });
  };

  const save = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    setMessage('');
    run(async () => {
      await onSave({ host: host.trim(), port: Number(port) });
      setMessage('Saved');
    });
  };

  return (
    <form className="panel" onSubmit={save}>
      <h2>{title}</h2>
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
      <p id="host-help" className="secondary">
        The address of your internet connection, or a name that leads to it. Use a name if your
        provider changes the address now and then.
      </p>
      <button type="button" className="fit" aria-disabled={isBusy} onClick={find}>
        Find the address
      </button>
      <p className="secondary">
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
      {error !== null && <ErrorNotice error={error} />}
      <div className="row">
        <button type="submit" className="primary" aria-disabled={isBusy}>
          {action}
        </button>
        <span role="status">
          {isBusy && 'Working'}
          {!isBusy && message}
        </span>
      </div>
    </form>
  );
}
