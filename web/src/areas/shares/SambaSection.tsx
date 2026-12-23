import { useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { removeShare, turnOnRegistry } from './api';
import type { Samba, Share, ShareUser } from './api';
import { PasswordForm } from './PasswordForm';
import { ShareForm } from './ShareForm';
import { useSave } from './useSave';

const storeNames: Record<Share['store'], string> = {
  file: 'Stored in smb.conf',
  registry: 'Stored in the registry',
};

type Open = { form: 'share'; share: Share | null } | { form: 'password'; user: ShareUser };

function whoCanConnect({ allows_guests, valid_users }: Share['settings']): string {
  if (allows_guests) {
    return 'Guests too';
  }
  if (valid_users === '') {
    return 'Every Samba user';
  }

  return valid_users.replaceAll('"', '');
}

interface ShareRowProps {
  share: Share;
  isInUse: boolean;
  onEdit: () => void;
  onRemove: () => void;
}

function ShareRow({ share, isInUse, onEdit, onRemove }: ShareRowProps): ReactNode {
  const { name, settings } = share;

  return (
    <tr>
      <th scope="row">
        {name}
        <span className="secondary line">{settings.path}</span>
        {settings.comment !== '' && <span className="secondary line">{settings.comment}</span>}
      </th>
      <td>
        {whoCanConnect(settings)}
        <span className="secondary line">
          {settings.is_writable && 'Read and write'}
          {!settings.is_writable && 'Read only'}
          {!settings.is_visible && ', hidden'}
        </span>
        <span className="secondary line">{storeNames[share.store]}</span>
        {!isInUse && <span className="tag warning">Not in use</span>}
      </td>
      <td className="shares-actions">
        <div className="row">
          {!share.is_special && (
            <button type="button" aria-label={`Edit the share ${name}`} onClick={onEdit}>
              Edit
            </button>
          )}
          <button type="button" aria-label={`Remove the share ${name}`} onClick={onRemove}>
            Remove
          </button>
        </div>
      </td>
    </tr>
  );
}

function RegistryNotice({ samba, onChanged }: { samba: Samba; onChanged: () => void }): ReactNode {
  const save = useSave(onChanged);
  const hasStored = samba.shares.some((share) => share.store === 'registry');

  return (
    <>
      <div className="notice shares-warning">
        <div className="notice-text">
          <strong>Samba does not use its registry yet</strong>
          <p>
            homepanel stores new shares there. Turning it on adds one line to smb.conf.
            {hasStored && ' The shares below that are not in use then become available.'}
          </p>
        </div>
        <button
          type="button"
          aria-disabled={save.isSaving}
          onClick={() => {
            save.run(() => turnOnRegistry(samba));
          }}
        >
          Turn on registry
        </button>
      </div>
      {save.error !== null && <ErrorNotice error={save.error} />}
    </>
  );
}

interface UserTableProps {
  users: ShareUser[];
  onSetPassword: (user: ShareUser) => void;
}

function UserTable({ users, onSetPassword }: UserTableProps): ReactNode {
  return (
    <table>
      <thead>
        <tr>
          <th scope="col">User</th>
          <th scope="col">Samba password</th>
          <th scope="col" className="shares-actions">
            Action
          </th>
        </tr>
      </thead>
      <tbody>
        {users.map((user) => (
          <tr key={user.username}>
            <th scope="row">{user.username}</th>
            <td>
              {user.has_password && 'Set'}
              {!user.has_password && 'Not set, cannot connect'}
            </td>
            <td className="shares-actions">
              <button
                type="button"
                aria-label={`Set password of the Samba user ${user.username}`}
                onClick={() => {
                  onSetPassword(user);
                }}
              >
                Set password
              </button>
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

interface SambaSectionProps {
  samba: Samba;
  onChanged: () => void;
}

export function SambaSection({ samba, onChanged }: SambaSectionProps): ReactNode {
  const [open, setOpen] = useState<Open | null>(null);
  const [removing, setRemoving] = useState<Share | null>(null);
  const [message, setMessage] = useState('');
  const heading = useRef<HTMLHeadingElement>(null);
  // The dialog gives focus back when it closes, and only then can the heading take it.
  const isRemoved = useRef(false);

  const close = (): void => {
    setOpen(null);
    heading.current?.focus();
  };
  /** Loads again, because a refused change often means that the page is out of date. */
  const cancel = (): void => {
    close();
    onChanged();
  };
  const finish = (done: string): void => {
    close();
    setMessage(done);
    onChanged();
  };
  const show = (form: Open): void => {
    setMessage('');
    setOpen(form);
  };

  return (
    <section className="shares-section">
      <div className="row shares-heading">
        <h2 ref={heading} tabIndex={-1}>
          Samba shares
        </h2>
        {samba.uses_registry && open === null && (
          <button
            type="button"
            className="primary"
            onClick={() => {
              show({ form: 'share', share: null });
            }}
          >
            Add share
          </button>
        )}
      </div>
      <p className="secondary">For Windows, macOS, Linux, phones and televisions.</p>
      <p role="status">{message}</p>
      {!samba.is_running && (
        <p className="notice shares-warning">
          <span>
            Samba is not running, so nobody can connect. Start smbd.service under{' '}
            <Link to="/services">Services</Link>.
          </span>
        </p>
      )}
      {!samba.uses_registry && <RegistryNotice samba={samba} onChanged={onChanged} />}

      {open?.form === 'share' && (
        <ShareForm
          key={open.share?.name}
          samba={samba}
          share={open.share}
          onCancel={cancel}
          onSaved={() => {
            finish('The share is saved.');
          }}
        />
      )}
      {open?.form === 'password' && (
        <PasswordForm
          key={open.user.username}
          username={open.user.username}
          onCancel={cancel}
          onSaved={() => {
            finish(`The Samba password of ${open.user.username} is set.`);
          }}
        />
      )}

      {samba.shares.length === 0 && <p>There are no Samba shares yet.</p>}
      {samba.shares.length > 0 && (
        <table>
          <thead>
            <tr>
              <th scope="col">Share</th>
              <th scope="col">Access</th>
              <th scope="col" className="shares-actions">
                Actions
              </th>
            </tr>
          </thead>
          <tbody>
            {samba.shares.map((share) => (
              <ShareRow
                key={`${share.store} ${share.name}`}
                share={share}
                isInUse={share.store === 'file' || samba.uses_registry}
                onEdit={() => {
                  show({ form: 'share', share });
                }}
                onRemove={() => {
                  setRemoving(share);
                }}
              />
            ))}
          </tbody>
        </table>
      )}
      <UserTable
        users={samba.users}
        onSetPassword={(user) => {
          show({ form: 'password', user });
        }}
      />

      {removing !== null && (
        <ConfirmDialog
          title={`Remove the share ${removing.name}?`}
          action="Remove share"
          onConfirm={async () => {
            await removeShare(samba, removing);
            isRemoved.current = true;
          }}
          onClose={() => {
            setRemoving(null);
            if (isRemoved.current) {
              isRemoved.current = false;
              finish(`The share ${removing.name} is removed.`);
            }
          }}
        >
          <p>
            Nobody can connect to it any more. The files in {removing.settings.path} stay on the
            server.
          </p>
        </ConfirmDialog>
      )}
    </section>
  );
}
