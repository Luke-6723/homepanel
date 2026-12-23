import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeAll, beforeEach, expect, test } from 'vitest';

import { ServicesPage } from '../../web/src/areas/services/ServicesPage';
import { fakeServer, json, refusal } from './fakeServer';
import { fakeStreams, streamTo } from './fakeStream';

const service = {
  name: 'example.service',
  kind: 'service',
  description: 'An example',
  state: 'active',
  detail: 'running',
  startup: 'enabled',
  access: null,
  next_run: null,
  last_run: null,
};

const units = [
  service,
  { ...service, name: 'broken.service', description: 'A broken one', state: 'failed' },
  { ...service, name: 'cleanup.timer', kind: 'timer', next_run: 1_700_000_000 },
  { ...service, name: 'ssh.socket', kind: 'socket', access: 'ssh' },
  { ...service, name: 'data.mount', kind: 'other', state: 'failed' },
];

beforeAll(() => {
  HTMLDialogElement.prototype.showModal = function showModal() {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function close() {
    this.open = false;
    this.dispatchEvent(new Event('close'));
  };
});

beforeEach(fakeStreams);

function open(path = '/services'): void {
  render(
    <MemoryRouter initialEntries={[path]}>
      <ServicesPage />
    </MemoryRouter>,
  );
  streamTo('/services/live').say(units);
}

function shownUnits(): (string | null)[] {
  return screen.queryAllByRole('button', { name: /\./ }).map((button) => button.textContent);
}

test('search and type narrow the list', async () => {
  const user = userEvent.setup();
  open();
  expect(shownUnits()).toEqual(['example.service', 'broken.service']);

  await user.type(screen.getByLabelText('Search'), 'BROKEN');
  expect(shownUnits()).toEqual(['broken.service']);

  await user.clear(screen.getByLabelText('Search'));
  await user.selectOptions(screen.getByLabelText('Type'), 'Timers');
  expect(shownUnits()).toEqual(['cleanup.timer']);
  expect(screen.getByText(/Next run/)).toBeTruthy();
});

test('the failed filter shows failed units of every type', () => {
  open('/services?failed=1');

  expect(shownUnits()).toEqual(['broken.service', 'data.mount']);
  expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('2 units have failed');
});

test('an ordinary service changes at once', async () => {
  const user = userEvent.setup();
  let body: unknown;
  fakeServer({
    'POST /api/services/units/example.service/change': (sent) => {
      body = sent;
      return json({ outcome: 'done' });
    },
  });
  open();

  await user.click(screen.getByRole('button', { name: 'example.service' }));
  await user.click(screen.getByRole('button', { name: 'Restart' }));

  expect(await screen.findByText('example.service was restarted.')).toBeTruthy();
  expect(body).toEqual({ action: 'restart', is_access_risk_accepted: false });
});

test('stopping SSH warns first and sends the acceptance', async () => {
  const user = userEvent.setup();
  let body: unknown;
  const calls = fakeServer({
    'POST /api/services/units/ssh.socket/change': (sent) => {
      body = sent;
      return json({ outcome: 'done' });
    },
  });
  open('/services?type=socket');

  await user.click(screen.getByRole('button', { name: 'ssh.socket' }));
  await user.click(screen.getByRole('button', { name: 'Stop' }));
  const dialog = within(screen.getByRole('dialog'));
  expect(dialog.getByText('You may lose access to this server.')).toBeTruthy();
  expect(dialog.getByText(/SSH is another way/)).toBeTruthy();
  await user.click(dialog.getByRole('button', { name: 'Cancel' }));
  expect(calls).toEqual([]);

  await user.click(screen.getByRole('button', { name: 'Stop' }));
  await user.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Stop' }));

  await waitFor(() => {
    expect(screen.queryByRole('dialog')).toBeNull();
  });
  expect(body).toEqual({ action: 'stop', is_access_risk_accepted: true });
});

test('a failed change says why', async () => {
  const user = userEvent.setup();
  fakeServer({
    'POST /api/services/units/broken.service/change': () =>
      refusal(422, 'tool_failed', 'The service did not start.'),
  });
  open('/services?failed=1');

  await user.click(screen.getByRole('button', { name: 'broken.service' }));
  await user.click(screen.getByRole('button', { name: 'Start' }));

  expect((await screen.findByRole('alert')).textContent).toContain('The service did not start.');
});

test('a lost connection is shown and keeps the list', () => {
  fakeServer({});
  open();

  streamTo('/services/live').drop();

  expect(screen.getByRole('alert').textContent).toContain('The live connection was lost.');
  expect(shownUnits()).toContain('example.service');
});
