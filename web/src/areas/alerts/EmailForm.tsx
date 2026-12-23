import { Mail } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';

import { FormDialog } from '../../components/FormDialog';
import { saveEmail } from './api';
import type { EmailSettings, EmailState } from './api';
import { ChannelRow } from './ChannelRow';
import type { ChannelFormProps } from './ChannelRow';
import { useAction } from './useAction';

interface EmailRowProps {
  saved: EmailState | null;
  onChanged: () => void;
}

const usualPorts: Record<EmailSettings['security'], string> = { starttls: '587', tls: '465' };

interface Fields {
  host: string;
  port: string;
  security: EmailSettings['security'];
  username: string;
  password: string;
  sender: string;
  recipients: string;
}

const emptyFields: Fields = {
  host: '',
  port: usualPorts.starttls,
  security: 'starttls',
  username: '',
  password: '',
  sender: '',
  recipients: '',
};

function toFields(saved: EmailState | null): Fields {
  if (saved === null) {
    return emptyFields;
  }

  const { settings } = saved;
  return {
    host: settings.host,
    port: String(settings.port),
    security: settings.security,
    username: settings.username,
    password: '',
    sender: settings.sender,
    recipients: settings.recipients.join(', '),
  };
}

function toSettings(fields: Fields): EmailSettings {
  return {
    host: fields.host.trim(),
    port: Number(fields.port),
    security: fields.security,
    username: fields.username.trim(),
    sender: fields.sender.trim(),
    recipients: fields.recipients.split(/[\s,;]+/).filter((address) => address !== ''),
  };
}

type MailFormProps = ChannelFormProps & Pick<EmailRowProps, 'saved'>;

function MailForm({ saved, title, error, isBusy, onSave, onClose }: MailFormProps): ReactNode {
  const [fields, setFields] = useState(() => toFields(saved));
  const update = (changed: Partial<Fields>): void => {
    setFields((current) => ({ ...current, ...changed }));
  };

  const chooseSecurity = (value: string): void => {
    let security: EmailSettings['security'] = 'starttls';
    if (value === 'tls') {
      security = 'tls';
    }
    if (fields.port === usualPorts[fields.security]) {
      update({ security, port: usualPorts[security] });
      return;
    }
    update({ security });
  };

  const save = (): void => {
    onSave(() => saveEmail(toSettings(fields), fields.password));
  };

  return (
    <FormDialog
      title={title}
      action="Save"
      error={error}
      isBusy={isBusy}
      onSubmit={save}
      onClose={onClose}
    >
      <label>
        Mail server
        <input
          name="host"
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          placeholder="mail.example.com"
          required
          value={fields.host}
          onChange={(event) => {
            update({ host: event.target.value });
          }}
        />
      </label>
      <div className="grid grid-cols-2 gap-3.5">
        <label>
          Encryption
          <select
            name="security"
            value={fields.security}
            onChange={(event) => {
              chooseSecurity(event.target.value);
            }}
          >
            <option value="starttls">STARTTLS</option>
            <option value="tls">TLS</option>
          </select>
        </label>
        <label>
          Port
          <input
            name="port"
            type="number"
            inputMode="numeric"
            min={1}
            max={65535}
            required
            value={fields.port}
            onChange={(event) => {
              update({ port: event.target.value });
            }}
          />
        </label>
      </div>
      <label>
        Username
        <input
          name="mail-username"
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          aria-describedby="mail-username-help"
          value={fields.username}
          onChange={(event) => {
            update({ username: event.target.value });
          }}
        />
      </label>
      <p id="mail-username-help" className="text-sm text-muted-foreground">
        Leave it empty if the mail server needs no sign-in.
      </p>
      <label>
        Password
        <input
          name="mail-password"
          type="password"
          autoComplete="new-password"
          aria-describedby="mail-password-help"
          value={fields.password}
          onChange={(event) => {
            update({ password: event.target.value });
          }}
        />
      </label>
      <p id="mail-password-help" className="text-sm text-muted-foreground">
        {saved?.has_password === true && 'One is saved. Leave this empty to keep it.'}
        {saved?.has_password !== true && 'Many providers want an app password here.'}
      </p>
      <label>
        Send from
        <input
          name="sender"
          type="email"
          autoComplete="off"
          required
          value={fields.sender}
          onChange={(event) => {
            update({ sender: event.target.value });
          }}
        />
      </label>
      <label>
        Send to
        <input
          name="recipients"
          type="text"
          inputMode="email"
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          required
          aria-describedby="recipients-help"
          value={fields.recipients}
          onChange={(event) => {
            update({ recipients: event.target.value });
          }}
        />
      </label>
      <p id="recipients-help" className="text-sm text-muted-foreground">
        Up to 10 addresses, with a comma between them.
      </p>
    </FormDialog>
  );
}

export function EmailRow({ saved, onChanged }: EmailRowProps): ReactNode {
  const action = useAction(onChanged);

  return (
    <ChannelRow
      channel="email"
      Icon={Mail}
      isSet={saved !== null}
      isReady={saved !== null}
      failure={saved?.failure ?? null}
      action={action}
      renderForm={(form) => <MailForm {...form} saved={saved} />}
      onRemoved={onChanged}
    >
      {saved === null && 'Sends through a mail server that you choose.'}
      {saved !== null && `Sends to ${saved.settings.recipients.join(', ')}.`}
    </ChannelRow>
  );
}
