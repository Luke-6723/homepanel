import { useState } from 'react';
import type { ReactNode } from 'react';

import { setSambaPassword } from './api';
import { FormPanel } from './FormPanel';
import { useSave } from './useSave';

interface PasswordFormProps {
  username: string;
  onSaved: () => void;
  onCancel: () => void;
}

export function PasswordForm({ username, onSaved, onCancel }: PasswordFormProps): ReactNode {
  const [password, setPassword] = useState('');
  const save = useSave(onSaved);

  return (
    <FormPanel
      title={`Samba password for ${username}`}
      action="Set password"
      error={save.error}
      isSaving={save.isSaving}
      onSubmit={() => {
        save.run(() => setSambaPassword(username, password));
      }}
      onCancel={onCancel}
    >
      <input type="hidden" name="username" autoComplete="username" value={username} />
      <label>
        New password
        <input
          type="password"
          required
          maxLength={127}
          autoComplete="new-password"
          value={password}
          onChange={(event) => {
            setPassword(event.target.value);
          }}
        />
      </label>
      <p className="secondary">
        Only for shares. The password for signing in to the server stays the same.
      </p>
    </FormPanel>
  );
}
