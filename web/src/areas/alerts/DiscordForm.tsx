import { useState } from 'react';
import type { ReactNode } from 'react';

import { saveDiscord } from './api';
import type { Setup } from './api';
import { ChannelPanel } from './ChannelPanel';
import { useAction } from './useAction';

interface DiscordFormProps {
  saved: Setup['discord'];
  onChanged: () => void;
}

export function DiscordForm({ saved, onChanged }: DiscordFormProps): ReactNode {
  const [webhook, setWebhook] = useState('');
  const action = useAction(onChanged);

  const save = (): void => {
    action.run(async () => {
      await saveDiscord(webhook);
      setWebhook('');
    }, 'Saved');
  };

  return (
    <ChannelPanel
      channel="discord"
      isSet={saved !== null}
      isReady={saved !== null}
      failure={saved?.failure ?? null}
      action={action}
      onSave={save}
      onRemoved={onChanged}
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
      <p id="webhook-help" className="secondary">
        {saved !== null && 'One is saved and is never shown again. '}
        Discord creates it in the settings of your server, under Integrations, Webhooks.
      </p>
    </ChannelPanel>
  );
}
