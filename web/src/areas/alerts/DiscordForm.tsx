import { Webhook } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';

import { FormDialog } from '../../components/FormDialog';
import { saveDiscord } from './api';
import type { Setup } from './api';
import { ChannelRow } from './ChannelRow';
import type { ChannelFormProps } from './ChannelRow';
import { useAction } from './useAction';

interface DiscordRowProps {
  saved: Setup['discord'];
  onChanged: () => void;
}

type WebhookFormProps = ChannelFormProps & Pick<DiscordRowProps, 'saved'>;

function WebhookForm({ saved, title, error, isBusy, onSave, onClose }: WebhookFormProps): ReactNode {
  const [webhook, setWebhook] = useState('');

  const save = (): void => {
    onSave(() => saveDiscord(webhook));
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
        {saved === null && 'Webhook address'}
        {saved !== null && 'New webhook address'}
        <input
          name="webhook"
          type="text"
          inputMode="url"
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          required
          aria-describedby="webhook-help"
          value={webhook}
          onChange={(event) => {
            setWebhook(event.target.value);
          }}
        />
      </label>
      <p id="webhook-help" className="text-sm text-muted-foreground">
        {saved !== null && 'One is saved and is never shown again. '}
        Discord creates it in the settings of your server, under Integrations, Webhooks.
      </p>
    </FormDialog>
  );
}

export function DiscordRow({ saved, onChanged }: DiscordRowProps): ReactNode {
  const action = useAction(onChanged);

  return (
    <ChannelRow
      channel="discord"
      Icon={Webhook}
      isSet={saved !== null}
      isReady={saved !== null}
      failure={saved?.failure ?? null}
      action={action}
      renderForm={(form) => <WebhookForm {...form} saved={saved} />}
      onRemoved={onChanged}
    >
      Posts in a channel of your Discord server.
    </ChannelRow>
  );
}
