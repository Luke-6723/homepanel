import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeAll, expect, test, vi } from 'vitest';

import { parseOther } from '../../web/src/areas/shares/otherSettings';
import { SharesPage } from '../../web/src/areas/shares/SharesPage';
import { fakeServer, json, refusal } from './fakeServer';

// jsdom has no modal dialogs.
beforeAll(() => {
  HTMLDialogElement.prototype.showModal = function showModal(): void {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function close(): void {
    this.open = false;
    this.dispatchEvent(new Event('close'));
  };
});

const media = {
  store: 'registry',
  name: 'media',
  is_special: false,
  settings: {
    path: '/srv/media',
    comment: 'Films',
    is_writable: true,
    allows_guests: false,
    is_visible: true,
    valid_users: 'alice',
    other: [{ name: 'create mask', value: '0644' }],
  },
};

const samba = {
  is_running: true,
  uses_registry: true,
  file_revision: 'file-1',
  registry_revision: 'registry-1',
  shares: [media],
  users: [{ username: 'alice', has_password: false }],
};

const nfs = {
  is_running: true,
  revision: 'exports-1',
  exports: [
    {
      file: '/etc/exports',
      revision: 'exports-1',
      line: 3,
      defaults: '',
      settings: {
        path: '/srv/media',
        clients: [{ host: '192.0.2.0/24', is_writable: false, options: 'sync' }],
      },
    },
  ],
};

function open(): void {
  render(
    <MemoryRouter>
      <SharesPage />
    </MemoryRouter>,
  );
}

test('an edited share is sent with its other settings and where it is stored', async () => {
  const user = userEvent.setup();
  const save = vi.fn(() => new Response(null, { status: 204 }));
  fakeServer({ 'GET /api/shares': () => json({ samba, nfs }), 'PUT /api/shares/samba': save });
  open();

  await user.click(await screen.findByRole('button', { name: 'Edit the share media' }));
  await user.click(screen.getByLabelText('People can change files'));
  await user.click(screen.getByRole('button', { name: 'Save share' }));

  expect(save).toHaveBeenCalledExactlyOnceWith({
    store: 'registry',
    revision: 'registry-1',
    name: 'media',
    settings: { ...media.settings, is_writable: false },
  });
  expect(await screen.findByText('The share is saved.')).toBeTruthy();
});

test('a refused change keeps what was typed', async () => {
  const user = userEvent.setup();
  fakeServer({
    'GET /api/shares': () => json({ samba, nfs }),
    'POST /api/shares/samba': () => refusal(422, 'invalid_input', 'There is no folder /srv/x.'),
  });
  open();

  await user.click(await screen.findByRole('button', { name: 'Add share' }));
  await user.type(screen.getByLabelText('Name'), 'new');
  await user.type(screen.getByLabelText('Folder on the server'), '/srv/x');
  await user.click(screen.getByRole('button', { name: 'Create share' }));

  expect((await screen.findByRole('alert')).textContent).toContain('There is no folder /srv/x.');
  expect(screen.getByLabelText<HTMLInputElement>('Name').value).toBe('new');
});

test('removing a share says that the files stay', async () => {
  const user = userEvent.setup();
  const remove = vi.fn(() => new Response(null, { status: 204 }));
  fakeServer({ 'GET /api/shares': () => json({ samba, nfs }), 'DELETE /api/shares/samba': remove });
  open();

  await user.click(await screen.findByRole('button', { name: 'Remove the share media' }));
  const dialog = screen.getByRole('dialog');
  expect(dialog.textContent).toContain('The files in /srv/media stay on the server.');
  await user.click(within(dialog).getByRole('button', { name: 'Remove share' }));

  expect(await screen.findByText('The share media is removed.')).toBeTruthy();
  expect(remove).toHaveBeenCalledOnce();
});

test('new shares wait until Samba uses its registry', async () => {
  const user = userEvent.setup();
  const turnOn = vi.fn(() => new Response(null, { status: 204 }));
  fakeServer({
    'GET /api/shares': () => json({ samba: { ...samba, uses_registry: false }, nfs }),
    'POST /api/shares/samba/registry': turnOn,
  });
  open();

  expect(await screen.findByText('Not in use')).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Add share' })).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Turn on registry' }));

  expect(turnOn).toHaveBeenCalledExactlyOnceWith({ revision: 'file-1' });
});

test('an export can get another client', async () => {
  const user = userEvent.setup();
  const save = vi.fn(() => new Response(null, { status: 204 }));
  fakeServer({ 'GET /api/shares': () => json({ samba, nfs }), 'PUT /api/shares/nfs': save });
  open();

  await user.click(await screen.findByRole('button', { name: 'Edit the export /srv/media' }));
  await user.click(screen.getByRole('button', { name: 'Add client' }));
  const second = screen.getByRole('group', { name: 'Client 2' });
  await user.type(within(second).getByLabelText('Address, network or name'), '192.0.2.9');
  await user.click(screen.getByRole('button', { name: 'Save export' }));

  expect(save).toHaveBeenCalledExactlyOnceWith({
    revision: 'exports-1',
    line: 3,
    export: {
      path: '/srv/media',
      clients: [
        { host: '192.0.2.0/24', is_writable: false, options: 'sync' },
        { host: '192.0.2.9', is_writable: true, options: 'sync,no_subtree_check' },
      ],
    },
  });
});

test('other settings are read one line at a time', () => {
  expect(parseOther('create mask = 0644\n\n veto files = /a=b/ ')).toEqual([
    { name: 'create mask', value: '0644' },
    { name: 'veto files', value: '/a=b/' },
  ]);
  expect(parseOther('create mask 0644')).toEqual({ badLine: 'create mask 0644' });
});
