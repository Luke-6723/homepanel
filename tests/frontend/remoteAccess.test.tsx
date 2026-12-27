import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { expect, test, vi } from 'vitest';

import { RemoteAccessPage } from '../../web/src/areas/remote-access/RemoteAccessPage';
import { fakeServer, json, refusal } from './fakeServer';

const config = '[Interface]\nPrivateKey = only-shown-once\n';

const phone = {
  id: 1,
  name: 'Phone',
  addresses: ['10.77.0.2'],
  created_at: 1_000,
  last_contact: 2_000,
  is_connected: true,
  has_old_endpoint: false,
};

const setup = {
  interface: 'hpvpn0',
  endpoint: { host: 'vpn.example.com', port: 51820 },
  networks: ['10.77.0.0/24'],
  addresses: ['10.77.0.1'],
  state: 'up',
  outside_change: null,
  proxy: 'open',
  is_ufw_enabled: false,
  devices: [phone],
};

const overview = {
  is_software_installed: true,
  server_address: '192.0.2.10',
  suggested_port: 51821,
  unmanaged: [{ name: 'wg0', is_up: true }],
  setup,
};

test('the first setup sends the chosen address and the free port', async () => {
  const user = userEvent.setup();
  const setUp = vi.fn(() => new Response(null, { status: 204 }));
  const calls = fakeServer({
    'GET /api/remote-access': () => json({ ...overview, setup: null }),
    'POST /api/remote-access/setup': setUp,
  });
  render(<RemoteAccessPage />, { wrapper: MemoryRouter });

  expect(await screen.findByText('Remote access is not set up')).toBeTruthy();
  expect(screen.getByRole('row', { name: 'wg0 Up' })).toBeTruthy();
  await user.type(screen.getByLabelText('Public address'), 'vpn.example.com');
  await user.click(screen.getByRole('button', { name: 'Set up' }));

  expect(setUp).toHaveBeenCalledWith({ host: 'vpn.example.com', port: 51821 });
  expect(calls).not.toContain('POST /api/remote-access/public-address');
});

test('the public address is only looked up when asked', async () => {
  const user = userEvent.setup();
  fakeServer({
    'GET /api/remote-access': () => json({ ...overview, setup: null }),
    'POST /api/remote-access/public-address': () => json({ address: '198.51.100.7' }),
  });
  render(<RemoteAccessPage />, { wrapper: MemoryRouter });

  await user.click(await screen.findByRole('button', { name: 'Find the address' }));

  expect(await screen.findByDisplayValue('198.51.100.7')).toBeTruthy();
});

test('the page says what to forward and whether a device made contact', async () => {
  fakeServer({ 'GET /api/remote-access': () => json(overview) });
  render(<RemoteAccessPage />, { wrapper: MemoryRouter });

  expect(await screen.findByText('1 device connected')).toBeTruthy();
  expect(screen.getByText('UDP port 51820')).toBeTruthy();
  expect(screen.getByText('192.0.2.10')).toBeTruthy();
  expect(screen.getByText(/A device has reached this server/)).toBeTruthy();
});

test('a new device is shown once and its key leaves the page on closing', async () => {
  const user = userEvent.setup();
  const addDevice = vi.fn(() => json({ config }));
  fakeServer({
    'GET /api/remote-access': () => json({ ...overview, setup: { ...setup, devices: [] } }),
    'POST /api/remote-access/devices': addDevice,
  });
  render(<RemoteAccessPage />, { wrapper: MemoryRouter });

  await user.click(await screen.findByRole('button', { name: 'Add device' }));
  await user.type(await screen.findByLabelText('Name'), 'Laptop');
  await user.click(screen.getByLabelText('Use this server for DNS'));
  const form = within(screen.getByRole('dialog', { name: 'Add a device' }));
  await user.click(form.getByRole('button', { name: 'Add device' }));

  expect(addDevice).toHaveBeenCalledWith({ name: 'Laptop', uses_server_dns: true });
  const dialog = await screen.findByRole('dialog', { name: 'Connect Laptop' });
  expect(within(dialog).getByRole('img', { name: /QR code/ })).toBeTruthy();
  expect(document.body.textContent).toContain('only-shown-once');
  await user.click(within(dialog).getByRole('button', { name: 'Close' }));

  expect(document.body.textContent).not.toContain('only-shown-once');
});

test('revoking asks first and says when it is done', async () => {
  const user = userEvent.setup();
  const calls = fakeServer({
    'GET /api/remote-access': () => json(overview),
    'DELETE /api/remote-access/devices/1': () => new Response(null, { status: 204 }),
  });
  render(<RemoteAccessPage />, { wrapper: MemoryRouter });

  await user.click(await screen.findByRole('button', { name: 'Actions for Phone' }));
  await user.click(await screen.findByRole('menuitem', { name: 'Revoke' }));
  expect(calls).not.toContain('DELETE /api/remote-access/devices/1');
  await user.click(await screen.findByRole('button', { name: 'Revoke device' }));

  expect(await screen.findByText('Phone can no longer connect.')).toBeTruthy();
});

test('a revoked device that the file still lists is explained', async () => {
  const user = userEvent.setup();
  const explanation = 'Phone is disconnected, but the file still lists it.';
  let devices = [phone];
  fakeServer({
    'GET /api/remote-access': () => json({ ...overview, setup: { ...setup, devices } }),
    'DELETE /api/remote-access/devices/1': () => {
      devices = [];
      return refusal(422, 'tool_failed', explanation);
    },
  });
  render(<RemoteAccessPage />, { wrapper: MemoryRouter });

  await user.click(await screen.findByRole('button', { name: 'Actions for Phone' }));
  await user.click(await screen.findByRole('menuitem', { name: 'Revoke' }));
  await user.click(await screen.findByRole('button', { name: 'Revoke device' }));

  expect(await screen.findByText(explanation)).toBeTruthy();
  await waitFor(() => {
    expect(screen.queryByRole('button', { name: 'Actions for Phone', hidden: true })).toBeNull();
  });
  expect(screen.queryByText('Phone can no longer connect.')).toBeNull();
});

test('an interface that is down can be started, and a refusal is shown', async () => {
  const user = userEvent.setup();
  fakeServer({
    'GET /api/remote-access': () => json({ ...overview, setup: { ...setup, state: 'down' } }),
    'POST /api/remote-access/repair': () => refusal(422, 'change_failed', 'The port is in use.'),
  });
  render(<RemoteAccessPage />, { wrapper: MemoryRouter });

  expect(await screen.findByText('Remote access is not working')).toBeTruthy();
  await user.click(screen.getByRole('button', { name: 'Start again' }));

  await waitFor(() => {
    expect(screen.getByText('The port is in use.')).toBeTruthy();
  });
});

test('a reverse proxy that refuses VPN devices is explained with the range to allow', async () => {
  fakeServer({
    'GET /api/remote-access': () => json({ ...overview, setup: { ...setup, proxy: 'refused' } }),
  });
  render(<RemoteAccessPage />, { wrapper: MemoryRouter });

  expect(await screen.findByText('Panel not reachable')).toBeTruthy();
  expect(screen.getByText(/Allow 10\.77\.0\.0\/24 there/)).toBeTruthy();
});

test('an unchecked reverse proxy is only mentioned while remote access is up', async () => {
  fakeServer({
    'GET /api/remote-access': () =>
      json({ ...overview, setup: { ...setup, state: 'turned_off', proxy: 'unknown' } }),
  });
  render(<RemoteAccessPage />, { wrapper: MemoryRouter });

  expect(await screen.findByText('UDP port 51820')).toBeTruthy();
  expect(screen.queryByText('Reverse proxy')).toBeNull();
});
