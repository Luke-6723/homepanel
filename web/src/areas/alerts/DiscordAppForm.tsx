import { MessageCircle, UserRoundPen } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';

import { FormDialog } from '../../components/FormDialog';
import { Button } from '../../components/ui/button';
import { MenuItem } from '../../components/ui/menu';
import { beginDiscordSignIn, saveDiscordApp } from './api';
import type { DiscordAppState } from './api';
import { ChannelRow } from './ChannelRow';
import type { ChannelFormProps } from './ChannelRow';
import { useAction } from './useAction';

interface DiscordAppRowProps {
  saved: DiscordAppState | null;
  onChanged: () => void;
}

const returnPath = '/alerts/discord';

function Instructions({ isOpen }: { isOpen: boolean }): ReactNode {
  return (
    <details open={isOpen} className="text-sm">
      <summary>How to prepare the app</summary>
      <ol className="mt-2 flex list-decimal flex-col gap-1 pl-5 wrap-anywhere">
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

type AppFormProps = ChannelFormProps & Pick<DiscordAppRowProps, 'saved'>;

function AppForm({ saved, title, error, isBusy, onSave, onClose }: AppFormProps): ReactNode {
  const [applicationId, setApplicationId] = useState(saved?.application_id ?? '');
  const [clientSecret, setClientSecret] = useState('');
  const [botToken, setBotToken] = useState('');

  const save = (): void => {
    onSave(() => saveDiscordApp(applicationId, clientSecret, botToken));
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
        <p className="text-sm text-muted-foreground">
          The secret and the token are saved. Leave them empty to keep them.
        </p>
      )}
    </FormDialog>
  );
}

export function DiscordAppRow({ saved, onChanged }: DiscordAppRowProps): ReactNode {
  const action = useAction(onChanged);
  const recipient = saved?.recipient ?? null;

  const signIn = (): void => {
    action.run(async () => {
      window.location.assign(await beginDiscordSignIn());
    }, 'Opening Discord');
  };

  return (
    <ChannelRow
      channel="discord_app"
      Icon={MessageCircle}
      isSet={saved !== null}
      isReady={recipient !== null}
      failure={saved?.failure ?? null}
      action={action}
      nextStep={
        saved !== null &&
        recipient === null && (
          <Button size="sm" variant="default" aria-disabled={action.isBusy} onClick={signIn}>
            Sign in with Discord
          </Button>
        )
      }
      menuItems={
        recipient !== null && (
          <MenuItem disabled={action.isBusy} onClick={signIn}>
            <UserRoundPen />
            Send to somebody else
          </MenuItem>
        )
      }
      renderForm={(form) => <AppForm {...form} saved={saved} />}
      onRemoved={onChanged}
    >
      {recipient === null && 'Your own Discord app sends you direct messages.'}
      {recipient !== null && (
        <>
          Your app sends direct messages to <strong>{recipient}</strong>.
        </>
      )}
    </ChannelRow>
  );
}
