import { FolderOpen, Pencil, Plus, Trash2 } from 'lucide-react';
import { useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { EmptyState } from '../../components/EmptyState';
import { ErrorNotice } from '../../components/ErrorNotice';
import { Notice } from '../../components/Notice';
import { Section } from '../../components/Section';
import { Badge } from '../../components/ui/badge';
import { Button } from '../../components/ui/button';
import { ActionMenu, MenuItem } from '../../components/ui/menu';
import { Table, TableCell, TableHead, TableRow, TableRowHead } from '../../components/ui/table';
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
    <TableRow>
      <TableRowHead>
        {name}
        <span className="block font-normal text-muted-foreground">{settings.path}</span>
        {settings.comment !== '' && (
          <span className="block font-normal text-muted-foreground">{settings.comment}</span>
        )}
      </TableRowHead>
      <TableCell className="wrap-anywhere">
        {whoCanConnect(settings)}
        <span className="block text-muted-foreground">
          {settings.is_writable && 'Read and write'}
          {!settings.is_writable && 'Read only'}
          {!settings.is_visible && ', hidden'}
        </span>
        {!isInUse && <Badge variant="warning">Not in use</Badge>}
      </TableCell>
      <TableCell className="text-muted-foreground max-sm:hidden">
        {storeNames[share.store]}
      </TableCell>
      <TableCell className="text-right">
        <ActionMenu label={`Actions for the share ${name}`}>
          {!share.is_special && (
            <MenuItem onClick={onEdit}>
              <Pencil />
              Edit
            </MenuItem>
          )}
          <MenuItem variant="destructive" onClick={onRemove}>
            <Trash2 />
            Remove
          </MenuItem>
        </ActionMenu>
      </TableCell>
    </TableRow>
  );
}

function RegistryNotice({ samba, onChanged }: { samba: Samba; onChanged: () => void }): ReactNode {
  const save = useSave(onChanged);
  const hasStored = samba.shares.some((share) => share.store === 'registry');

  return (
    <>
      <Notice
        title="Samba does not use its registry yet"
        action={
          <Button
            size="sm"
            aria-disabled={save.isSaving}
            onClick={() => {
              save.run(() => turnOnRegistry(samba));
            }}
          >
            Turn on registry
          </Button>
        }
      >
        <p>
          homepanel stores new shares there. Turning it on adds one line to smb.conf.
          {hasStored && ' The shares below that are not in use then become available.'}
        </p>
      </Notice>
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
    <Table>
      <thead>
        <tr>
          <TableHead>User</TableHead>
          <TableHead>Samba password</TableHead>
          <TableHead>
            <span className="visually-hidden">Actions</span>
          </TableHead>
        </tr>
      </thead>
      <tbody>
        {users.map((user) => (
          <TableRow key={user.username}>
            <TableRowHead>{user.username}</TableRowHead>
            <TableCell>
              {user.has_password && <Badge variant="success">Set</Badge>}
              {!user.has_password && (
                <span className="text-muted-foreground">Not set, cannot connect</span>
              )}
            </TableCell>
            <TableCell className="text-right">
              <Button
                size="sm"
                aria-label={`Set password of the Samba user ${user.username}`}
                onClick={() => {
                  onSetPassword(user);
                }}
              >
                Set password
              </Button>
            </TableCell>
          </TableRow>
        ))}
      </tbody>
    </Table>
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
  // The row that had the focus is gone then, so the heading takes it.
  const isRemoved = useRef(false);

  const finish = (done: string): void => {
    setOpen(null);
    setMessage(done);
    onChanged();
  };
  /** Loads again, because a refused change often means that the page is out of date. */
  const cancel = (): void => {
    setOpen(null);
    onChanged();
  };
  const show = (form: Open): void => {
    setMessage('');
    setOpen(form);
  };

  return (
    <>
      {!samba.is_running && (
        <Notice title="Samba is not running">
          <p>
            Nobody can connect. Start smbd.service under <Link to="/services">Services</Link>.
          </p>
        </Notice>
      )}
      {!samba.uses_registry && <RegistryNotice samba={samba} onChanged={onChanged} />}

      <Section
        title="Samba shares"
        description="For Windows, macOS, Linux, phones and televisions."
        headingRef={heading}
        status={message}
        action={
          samba.uses_registry && (
            <Button
              variant="default"
              onClick={() => {
                show({ form: 'share', share: null });
              }}
            >
              <Plus />
              Add share
            </Button>
          )
        }
      >
        {samba.shares.length === 0 && (
          <EmptyState Icon={FolderOpen}>There are no Samba shares yet.</EmptyState>
        )}
        {samba.shares.length > 0 && (
          <Table>
            <thead>
              <tr>
                <TableHead>Share</TableHead>
                <TableHead>Access</TableHead>
                <TableHead className="max-sm:hidden">Settings</TableHead>
                <TableHead className="w-16">
                  <span className="visually-hidden">Actions</span>
                </TableHead>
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
                    setMessage('');
                    setRemoving(share);
                  }}
                />
              ))}
            </tbody>
          </Table>
        )}
      </Section>
      <Section
        title="Samba users"
        description="Samba keeps its own passwords, apart from the ones for signing in to the server."
      >
        <UserTable
          users={samba.users}
          onSetPassword={(user) => {
            show({ form: 'password', user });
          }}
        />
      </Section>

      {open?.form === 'share' && (
        <ShareForm
          samba={samba}
          share={open.share}
          onClose={cancel}
          onSaved={() => {
            finish('The share is saved.');
          }}
        />
      )}
      {open?.form === 'password' && (
        <PasswordForm
          username={open.user.username}
          onClose={cancel}
          onSaved={() => {
            finish(`The Samba password of ${open.user.username} is set.`);
          }}
        />
      )}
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
              heading.current?.focus();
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
    </>
  );
}
