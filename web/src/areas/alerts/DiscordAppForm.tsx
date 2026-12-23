import { useState } from 'react';
import type { ReactNode } from 'react';

import { beginDiscordSignIn, saveDiscordApp } from './api';
import type { DiscordAppState } from './api';
import { ChannelPanel } from './ChannelPanel';
import { useAction } from './useAction';

interface DiscordAppFormProps {
  saved: DiscordAppState | null;
  onChanged: () => void;
}

const returnPath = '/alerts/discord';

function Instructions({ isOpen }: { isOpen: boolean }): ReactNode {
  return (
    <details open={isOpen}>
      <summary>How to prepare the app</summary>
      <ol>
        <li>
          Create an app in the{' '}
          <a href="https://discord.com/developers/applications" target="_blank" rel="noreferrer">
            Discord developer portal
          </a>
          .
        </li>
        <li>On its Installation page, allow User Install.</li>
        <li>
          On its OAuth2 page, add this redirect:{' '}
          <code>{`${window.location.origin}${returnPath}`}</code>
        </li>
        <li>
          Copy the application ID from General Information, the client secret from OAuth2 and the
          token from Bot.
        </li>
      </ol>
    </details>
  );
}

export function DiscordAppForm({ saved, onChanged }: DiscordAppFormProps): ReactNode {
  const [applicationId, setApplicationId] = useState(saved?.application_id ?? '');
  const [clientSecret, setClientSecret] = useState('');
  const [botToken, setBotToken] = useState('');
  const action = useAction(onChanged);
  const recipient = saved?.recipient ?? null;

  const save = (): void => {
    action.run(async () => {
      await saveDiscordApp(applicationId, clientSecret, botToken);
      setClientSecret('');
      setBotToken('');
    }, 'Saved');
  };
  const signIn = (): void => {
    action.run(async () => {
      window.location.assign(await beginDiscordSignIn());
    }, 'Opening Discord');
  };

  return (
    <ChannelPanel
      channel="discord_app"
      isSet={saved !== null}
      isReady={recipient !== null}
      failure={saved?.failure ?? null}
      action={action}
      onSave={save}
      onRemoved={() => {
        setApplicationId('');
        onChanged();
      }}
    >
      {recipient !== null && (
        <p>
          Your app sends direct messages to <strong>{recipient}</strong>.
        </p>
      )}
      {recipient === null && <p>Your own Discord app sends you direct messages.</p>}
      {saved !== null && (
        <button type="button" className="fit" aria-disabled={action.isBusy} onClick={signIn}>
          {recipient === null && 'Sign in with Discord'}
          {recipient !== null && 'Send to somebody else'}
        </button>
      )}
      <Instructions isOpen={saved === null} />
      <label>
        Application ID
        <input
          name="application-id"
          inputMode="numeric"
          autoComplete="off"
          required
          value={applicationId}
          onChange={(event) => {
            setApplicationId(event.target.value);
          }}
        />
      </label>
      <label>
        Client secret
        <input
          name="client-secret"
          type="password"
          autoComplete="new-password"
          required={saved === null}
          value={clientSecret}
          onChange={(event) => {
            setClientSecret(event.target.value);
          }}
        />
      </label>
      <label>
        Bot token
        <input
          name="bot-token"
          type="password"
          autoComplete="new-password"
          required={saved === null}
          value={botToken}
          onChange={(event) => {
            setBotToken(event.target.value);
          }}
        />
      </label>
      {saved !== null && (
        <p className="secondary">
          The secret and the token are saved. Leave them empty to keep them.
        </p>
      )}
    </ChannelPanel>
  );
}
