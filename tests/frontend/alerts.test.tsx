import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, test } from 'vitest';

import { AlertsPage } from '../../web/src/areas/alerts/AlertsPage';
import { fakeServer, json } from './fakeServer';

const nothingSet = {
  rules: {
    disk_health: true,
    disk_space: true,
    temperature: true,
    failed_units: true,
    stopped_containers: true,
    security_updates: true,
    new_address: true,
  },
  thresholds: { disk_used_percent: 90, disk_celsius: 50, processor_celsius: 85 },
  discord: null,
  email: null,
};

const mail = {
  settings: {
    host: 'mail.example.com',
    port: 587,
    security: 'starttls',
    username: 'panel',
    sender: 'panel@example.com',
    recipients: ['one@example.com', 'two@example.com'],
  },
  has_password: true,
  failure: null,
};

const noHistory = { 'GET /api/alerts/history': () => json({ alerts: [], has_more: false }) };

function alert(id: number, deliveries: object[]): object {
  return {
    id,
    at: 1_700_000_000,
    event: 'started',
    title: `problem ${String(id)}`,
    detail: '',
    deliveries,
  };
}

function panelOf(name: string): HTMLElement {
  const panel = screen.getByRole('heading', { level: 2, name }).closest('form');
  if (panel === null) {
    throw new Error(`There is no form called ${name}.`);
  }

  return panel;
}

test('a webhook can be saved and is then gone from the page', async () => {
  const user = userEvent.setup();
  let setup: object = nothingSet;
  let saved: unknown;
  fakeServer({
    ...noHistory,
    'GET /api/alerts/setup': () => json(setup),
    'PUT /api/alerts/channels/discord': (body) => {
      saved = body;
      setup = { ...nothingSet, discord: { failure: null } };
      return json(setup);
    },
  });
  render(<AlertsPage />);

  const field = await screen.findByLabelText<HTMLInputElement>('Webhook address');
  expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Alerts are not set up');
  await user.type(field, 'https://discord.com/api/webhooks/1/a{Enter}');

  expect(await screen.findByText('Alerts are sent by Discord')).toBeTruthy();
  expect(saved).toEqual({ webhook: 'https://discord.com/api/webhooks/1/a' });
  expect(screen.getByLabelText<HTMLInputElement>('New webhook address').value).toBe('');
});

test('a test shows the error of the mail server', async () => {
  const user = userEvent.setup();
  fakeServer({
    ...noHistory,
    'GET /api/alerts/setup': () => json({ ...nothingSet, email: mail }),
    'POST /api/alerts/channels/email/test': () => json({ error: '535 wrong password' }),
  });
  render(<AlertsPage />);

  await user.click(await screen.findByRole('button', { name: 'Send a test' }));

  const notice = await screen.findByRole('alert');
  expect(notice.textContent).toContain('The test did not arrive.');
  expect(notice.textContent).toContain('535 wrong password');
});

test('saving mail settings keeps the password unless a new one is typed', async () => {
  const user = userEvent.setup();
  let saved: unknown;
  fakeServer({
    ...noHistory,
    'GET /api/alerts/setup': () => json({ ...nothingSet, email: mail }),
    'PUT /api/alerts/channels/email': (body) => {
      saved = body;
      return json({});
    },
  });
  render(<AlertsPage />);

  await user.selectOptions(await screen.findByLabelText('Encryption'), 'TLS');
  expect(screen.getByLabelText<HTMLInputElement>('Port').value).toBe('465');
  await user.click(within(panelOf('Email')).getByRole('button', { name: 'Save' }));

  await screen.findByText('Saved');
  expect(saved).toEqual({ ...mail.settings, security: 'tls', port: 465, password: null });
});

test('removing a channel asks first and does not save the form', async () => {
  const user = userEvent.setup();
  const calls = fakeServer({
    ...noHistory,
    'GET /api/alerts/setup': () => json({ ...nothingSet, email: mail }),
    'DELETE /api/alerts/channels/email': () => json({}),
  });
  HTMLDialogElement.prototype.showModal = function showModal() {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function close() {
    this.open = false;
    this.dispatchEvent(new Event('close'));
  };
  render(<AlertsPage />);

  await user.click(await screen.findByRole('button', { name: 'Remove' }));
  const dialog = await screen.findByRole('dialog');
  await user.click(within(dialog).getByRole('button', { name: 'Remove' }));

  await waitFor(() => {
    expect(screen.queryByRole('dialog')).toBeNull();
  });
  expect(calls).toContain('DELETE /api/alerts/channels/email');
  expect(calls.some((call) => call.startsWith('PUT'))).toBe(false);
});

test('rules are saved with their limits', async () => {
  const user = userEvent.setup();
  let saved: unknown;
  fakeServer({
    ...noHistory,
    'GET /api/alerts/setup': () => json(nothingSet),
    'PUT /api/alerts/rules': (body) => {
      saved = body;
      return json(nothingSet);
    },
  });
  render(<AlertsPage />);

  await user.click(await screen.findByLabelText('A container stops'));
  const limit = screen.getByLabelText('Limit in % used');
  await user.clear(limit);
  await user.type(limit, '80{Enter}');

  await screen.findByText('Saved');
  expect(saved).toEqual({
    rules: { ...nothingSet.rules, stopped_containers: false },
    thresholds: { ...nothingSet.thresholds, disk_used_percent: 80 },
  });
});

test('history shows failed deliveries in words and loads older alerts', async () => {
  const user = userEvent.setup();
  const waiting = {
    channel: 'email',
    status: 'waiting',
    attempts: 2,
    next_attempt_at: 1_700_000_100,
    error: 'connection refused',
  };
  fakeServer({
    'GET /api/alerts/setup': () => json(nothingSet),
    'GET /api/alerts/history': () => json({ alerts: [alert(9, [waiting])], has_more: true }),
    'GET /api/alerts/history?before=9': () => json({ alerts: [alert(3, [])], has_more: false }),
  });
  render(<AlertsPage />);

  expect(await screen.findByText('Trying again')).toBeTruthy();
  expect(screen.getByText('connection refused')).toBeTruthy();
  await user.click(screen.getByRole('button', { name: 'Show older' }));

  const older = (await screen.findByText('problem 3')).closest('tr');
  expect(document.activeElement).toBe(older);
  expect(screen.queryByRole('button', { name: 'Show older' })).toBeNull();
});
