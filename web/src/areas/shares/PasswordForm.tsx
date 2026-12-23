import { useState } from 'react';
import type { ReactNode } from 'react';

import { FormDialog } from '../../components/FormDialog';
import { setSambaPassword } from './api';
import { useSave } from './useSave';

interface PasswordFormProps {
  username: string;
  onSaved: () => void;
  onClose: () => void;
}

export function PasswordForm({ username, onSaved, onClose }: PasswordFormProps): ReactNode {
  const [password, setPassword] = useState('');
  const save = useSave(onSaved);

  return (
    <FormDialog
      title={`Samba password for ${username}`}
      action="Set password"
      error={save.error}
      isBusy={save.isSaving}
      onSubmit={() => {
        save.run(() => setSambaPassword(username, password));
      }}
      onClose={onClose}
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
      <p className="text-sm text-muted-foreground">
        Only for shares. The password for signing in to the server stays the same.
      </p>
    </FormDialog>
  );
}
