import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, expect, test } from 'vitest';

import { LogsPage } from '../../web/src/areas/logs/LogsPage';
import { canFollow, readFilter, toQuery } from '../../web/src/areas/logs/filter';
import { fakeServer, json } from './fakeServer';
import { FakeStream, fakeStreams, waitForStream } from './fakeStream';
import { pageStatus } from './pageStatus';

const NOW = 1_700_000_000;

function entry(cursor: string, priority = 'info'): object {
  return {
    cursor,
    at: NOW,
    priority,
    source: 'example',
    unit: 'example.service',
    message: `message ${cursor}`,
    is_shortened: false,
  };
}

function open(path = '/logs'): void {
  render(
    <MemoryRouter initialEntries={[path]}>
      <LogsPage />
    </MemoryRouter>,
  );
}

function messages(): (string | undefined)[] {
  return screen.queryAllByText(/^message /).map((element) => element.textContent);
}

beforeEach(fakeStreams);

test('a period becomes a start time', () => {
  const filter = readFilter(new URLSearchParams('period=hour&priority=error&text=a b'));

  expect(toQuery(filter, NOW).toString()).toBe(`priority=error&text=a+b&since=${String(NOW - 3600)}`);
});

test('own times are used only when they are valid', () => {
  const filter = readFilter(new URLSearchParams('period=custom&from=2026-01-02T03:04&to=nonsense'));
  const since = new Date('2026-01-02T03:04').getTime() / 1000;

  expect(toQuery(filter, NOW).toString()).toBe(`since=${String(since)}`);
});

test('a period with an end cannot be followed', () => {
  expect(canFollow(readFilter(new URLSearchParams('period=custom&to=2026-01-02T03:04')))).toBe(false);
  expect(canFollow(readFilter(new URLSearchParams('period=custom')))).toBe(true);
});

test('the form searches when it is sent and completes the unit name', async () => {
  const user = userEvent.setup();
  const calls = fakeServer({
    'GET /api/logs': () => json({ entries: [entry('1')], has_more: false }),
    'GET /api/logs?unit=ssh.service&priority=warning': () =>
      json({ entries: [entry('2', 'error')], has_more: false }),
  });
  open();
  await screen.findByText('message 1');

  await user.type(screen.getByLabelText('Unit'), 'ssh');
  await user.selectOptions(screen.getByLabelText('Priority'), 'Warnings and worse');
  expect(calls).toHaveLength(1);
  await user.click(screen.getByRole('button', { name: 'Show' }));

  await screen.findByText('message 2');
  expect(messages()).toEqual(['message 2']);
  expect(screen.getByText('Error')).toBeTruthy();
  expect(pageStatus()).toBe('Log of ssh.service');
});

test('older entries are added below', async () => {
  const user = userEvent.setup();
  fakeServer({
    'GET /api/logs': () => json({ entries: [entry('3'), entry('2')], has_more: true }),
    'GET /api/logs?from=2': () => json({ entries: [entry('1')], has_more: false }),
  });
  open();

  await user.click(await screen.findByRole('button', { name: 'Show older' }));

  await screen.findByText('message 1');
  expect(messages()).toEqual(['message 3', 'message 2', 'message 1']);
  expect(screen.queryByRole('button', { name: 'Show older' })).toBeNull();
});

test('following adds new entries on top and stops when it is turned off', async () => {
  const user = userEvent.setup();
  fakeServer({ 'GET /api/logs': () => json({ entries: [entry('1')], has_more: false }) });
  open();
  await screen.findByText('message 1');

  await user.click(screen.getByLabelText(/Follow live/));
  const stream = await waitForStream('/logs/live');
  expect(stream.address).toBe('/logs/live?from=1');
  stream.say([entry('2'), entry('3')]);
  expect(messages()).toEqual(['message 3', 'message 2', 'message 1']);

  await user.click(screen.getByLabelText(/Follow live/));
  expect(FakeStream.all).toEqual([]);

  await user.click(screen.getByLabelText(/Follow live/));
  expect((await waitForStream('/logs/live')).address).toBe('/logs/live?from=3');
});
