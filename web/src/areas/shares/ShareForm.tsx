import { useState } from 'react';
import type { ReactNode } from 'react';

import { FormDialog } from '../../components/FormDialog';
import { saveShare } from './api';
import type { Samba, Share, ShareSettings } from './api';
import { formatOther, parseOther } from './otherSettings';
import { useSave } from './useSave';

const newShare: ShareSettings = {
  path: '',
  comment: '',
  is_writable: true,
  allows_guests: false,
  is_visible: true,
  valid_users: '',
  other: [],
};

type Choice = 'is_writable' | 'allows_guests' | 'is_visible';

const choices: { key: Choice; label: string }[] = [
  { key: 'is_writable', label: 'People can change files' },
  { key: 'allows_guests', label: 'Open to guests, without a password' },
  { key: 'is_visible', label: 'Show in the list of shares' },
];

interface ShareFormProps {
  samba: Samba;
  /** Empty for a new share. */
  share: Share | null;
  onSaved: () => void;
  onClose: () => void;
}

export function ShareForm({ samba, share, onSaved, onClose }: ShareFormProps): ReactNode {
  const [name, setName] = useState(share?.name ?? '');
  const [settings, setSettings] = useState(share?.settings ?? newShare);
  const [other, setOther] = useState(formatOther(settings.other));
  const save = useSave(onSaved);

  let title = 'New share';
  let action = 'Create share';
  if (share !== null) {
    title = `Edit ${share.name}`;
    action = 'Save share';
  }

  const change = (part: Partial<ShareSettings>): void => {
    setSettings((current) => ({ ...current, ...part }));
  };
  const submit = (): void => {
    const parsed = parseOther(other);
    if ('badLine' in parsed) {
      save.refuse(`Write other settings as "name = value". This line is different: ${parsed.badLine}`);
      return;
    }
    const wanted: ShareSettings = {
      ...settings,
      path: settings.path.trim(),
      comment: settings.comment.trim(),
      valid_users: settings.valid_users.trim(),
      other: parsed,
    };
    save.run(() => saveShare(samba, share, name.trim(), wanted));
  };

  return (
    <FormDialog
      title={title}
      action={action}
      error={save.error}
      isBusy={save.isSaving}
      onSubmit={submit}
      onClose={onClose}
    >
      {share === null && (
        <label>
          Name
          <input
            required
            maxLength={80}
            autoComplete="off"
            value={name}
            onChange={(event) => {
              setName(event.target.value);
            }}
          />
        </label>
      )}
      <label>
        Folder on the server
        <input
          required
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          placeholder="/srv/media"
          value={settings.path}
          onChange={(event) => {
            change({ path: event.target.value });
          }}
        />
      </label>
      <label>
        Description
        <input
          autoComplete="off"
          value={settings.comment}
          onChange={(event) => {
            change({ comment: event.target.value });
          }}
        />
      </label>
      <div>
        <label>
          Who can connect
          <input
            autoComplete="off"
            autoCapitalize="none"
            spellCheck={false}
            aria-describedby="share-users-help"
            value={settings.valid_users}
            onChange={(event) => {
              change({ valid_users: event.target.value });
            }}
          />
        </label>
        <p id="share-users-help" className="text-sm text-muted-foreground">
          User names with spaces between them, and @ before a group. Empty means every user with a
          Samba password.
        </p>
      </div>
      <div>
        {choices.map(({ key, label }) => (
          <label key={key} className="choice">
            <input
              type="checkbox"
              checked={settings[key]}
              onChange={(event) => {
                change({ [key]: event.target.checked });
              }}
            />
            {label}
          </label>
        ))}
      </div>
      <details open={settings.other.length > 0}>
        <summary>Other settings</summary>
        <label>
          One on each line, like in smb.conf
          <textarea
            className="min-h-28 resize-y py-2"
            autoCapitalize="none"
            spellCheck={false}
            placeholder="create mask = 0644"
            value={other}
            onChange={(event) => {
              setOther(event.target.value);
            }}
          />
        </label>
      </details>
      <p className="text-sm text-muted-foreground">
        The rights of the files themselves still apply. People who are connected now get the new
        settings when they connect again.
      </p>
    </FormDialog>
  );
}
