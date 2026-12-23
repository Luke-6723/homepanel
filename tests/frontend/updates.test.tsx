import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeAll, beforeEach, expect, test, vi } from 'vitest';

import { InstallSoftware } from '../../web/src/areas/updates/InstallSoftware';
import { UpdatesPage } from '../../web/src/areas/updates/UpdatesPage';
import { fakeServer, json } from './fakeServer';

class FakeSocket {
  static latest: FakeSocket | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;

  constructor() {
    FakeSocket.latest = this;
  }

  close(): void {
    this.onmessage = null;
  }
}

function send(run: unknown): void {
  act(() => {
    FakeSocket.latest?.onmessage?.({ data: JSON.stringify({ run }) });
  });
}

const run = {
  work: { type: 'updates', value: 'security' },
  state: 'running',
  started_at: 1000,
  finished_at: null,
  kept_files: [],
  output: 'Unpacking openssl\n',
};

const overview = {
  checked_at: 1000,
  packages: [
    { name: 'openssl', installed: '1', available: '2', is_security: true },
    { name: 'nano', installed: '1', available: '2', is_security: false },
  ],
  held_back: ['snapd'],
  reboot: { packages: ['linux-base'] },
};

const nothing = { checked_at: 1000, packages: [], held_back: [], reboot: null };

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

beforeEach(() => {
  vi.stubGlobal('WebSocket', FakeSocket);
});

test('security updates are marked and can be installed alone', async () => {
  const user = userEvent.setup();
  const install = vi.fn(() => new Response(null, { status: 204 }));
  fakeServer({
    'GET /api/updates': () => json(overview),
    'POST /api/updates/install': install,
  });
  render(<UpdatesPage />);

  expect(await screen.findByText('1 security update is ready')).toBeTruthy();
  expect(screen.getByRole('row', { name: /openssl/ }).textContent).toContain('Security');
  expect(screen.getByText(/snapd/)).toBeTruthy();
  await user.click(screen.getByRole('button', { name: 'Install security updates' }));

  expect(install).toHaveBeenCalledExactlyOnceWith({ scope: 'security' });
});

test('a running installation shows its output and then what it kept', async () => {
  const user = userEvent.setup();
  const calls = fakeServer({ 'GET /api/updates': () => json(overview) });
  render(<UpdatesPage />);
  await screen.findByText('1 security update is ready');

  send(run);
  expect(screen.getByText('Installing packages')).toBeTruthy();
  expect(screen.getByText(/Unpacking openssl/)).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Restart server' })).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Install all updates' }));
  expect(calls).not.toContain('POST /api/updates/install');

  const before = calls.length;
  send({ ...run, state: 'succeeded', finished_at: 1100, kept_files: ['/etc/a.conf.dpkg-dist'] });
  expect(screen.getByText('/etc/a.conf.dpkg-dist')).toBeTruthy();
  expect(calls.length).toBe(before + 1);
});

test('a restart needs a confirmation', async () => {
  const user = userEvent.setup();
  const restart = vi.fn(() => new Response(null, { status: 204 }));
  fakeServer({
    'GET /api/updates': () => json({ ...nothing, reboot: { packages: ['linux-base'] } }),
    'POST /api/updates/reboot': restart,
  });
  render(<UpdatesPage />);

  await user.click(await screen.findByRole('button', { name: 'Restart server' }));
  expect(restart).not.toHaveBeenCalled();
  await user.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Restart server' }));

  expect(restart).toHaveBeenCalledOnce();
  expect(await screen.findByText(/The server is restarting/)).toBeTruthy();
});

test('a refusal says what the server is busy with', async () => {
  const user = userEvent.setup();
  const message = 'The server is busy: preparing a disk. Try again when that is done.';
  const refuse = (): Response => json({ code: 'invalid_input', message, detail: null }, 422);
  fakeServer({
    'GET /api/updates': () => json(overview),
    'POST /api/updates/reboot': refuse,
    'POST /api/updates/install': refuse,
  });
  render(<UpdatesPage />);

  await user.click(await screen.findByRole('button', { name: 'Install all updates' }));
  expect((await screen.findByRole('alert')).textContent).toBe(message);

  await user.click(screen.getByRole('button', { name: 'Restart server' }));
  const dialog = within(await screen.findByRole('dialog'));
  await user.click(dialog.getByRole('button', { name: 'Restart server' }));
  expect((await dialog.findByRole('alert')).textContent).toBe(message);
});

test('nothing to install is said plainly', async () => {
  fakeServer({ 'GET /api/updates': () => json(nothing) });
  render(<UpdatesPage />);

  expect(await screen.findByText('Everything is up to date')).toBeTruthy();
  expect(screen.queryByRole('button', { name: /Install/ })).toBeNull();
});

test('missing software is installed and the page is told once', async () => {
  const user = userEvent.setup();
  const install = vi.fn(() => new Response(null, { status: 204 }));
  const onInstalled = vi.fn();
  fakeServer({ 'POST /api/updates/software': install });
  render(<InstallSoftware software="samba" onInstalled={onInstalled} />);

  await user.click(screen.getByRole('button', { name: 'Install Samba' }));
  expect(install).toHaveBeenCalledExactlyOnceWith({ software: 'samba' });
  const samba = { ...run, work: { type: 'software', value: 'samba' } };
  send(samba);
  expect(screen.getByText('Installing')).toBeTruthy();
  send({ ...samba, state: 'succeeded', finished_at: 1100 });
  send({ ...samba, state: 'succeeded', finished_at: 1100 });

  expect(onInstalled).toHaveBeenCalledOnce();
});
