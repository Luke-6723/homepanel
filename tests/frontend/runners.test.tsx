import { render, screen, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router';
import { beforeEach, expect, test } from 'vitest';

import { App } from '../../web/src/App';
import { formatAgo, formatDuration } from '../../web/src/areas/runners/jobText';
import { fakeServer, json, session } from './fakeServer';
import { fakeStreams, waitForStream } from './fakeStream';
import { pageStatus } from './pageStatus';

const NOW = 1_700_000_000;
const MIB = 1024 ** 2;
const GIB = 1024 ** 3;

const running = {
  name: 'build',
  runner: 'one',
  started_at: NOW - 75,
  finished_at: null,
  result: 'running',
};
const failed = {
  name: 'test',
  runner: 'two',
  started_at: NOW - 200,
  finished_at: NOW - 180,
  result: 'failed',
};

const busy = {
  unit: 'actions.runner.example.one.service',
  name: 'one',
  status: 'busy',
  job: running,
  memory_bytes: 2 * GIB,
  memory_peak_bytes: 3 * GIB,
  memory_limit_bytes: 8 * GIB,
  busy_threads: 1.52,
  memory_kills: 0,
};
const idle = {
  ...busy,
  unit: 'actions.runner.example.two.service',
  name: 'two',
  status: 'idle',
  job: failed,
  memory_bytes: 50 * MIB,
  memory_limit_bytes: null,
  busy_threads: null,
};

const state = { now: NOW, processor_threads: 8, runners: [busy, idle], jobs: [running, failed] };

async function open(message: unknown): Promise<void> {
  render(
    <MemoryRouter initialEntries={['/runners']}>
      <App />
    </MemoryRouter>,
  );
  (await waitForStream('/runners/live')).say(message);
}

beforeEach(() => {
  localStorage.clear();
  fakeStreams();
  fakeServer({ 'GET /api/session': () => json(session) });
});

test('each runner shows its job and what it uses', async () => {
  await open(state);

  expect(pageStatus()).toBe('1 of 2 are running a job');
  const one = within(screen.getByRole('region', { name: 'one' }));
  expect(one.getByText('Busy')).toBeTruthy();
  expect(one.getByText('build')).toBeTruthy();
  expect(one.getByText('Running for 1 min 15 s')).toBeTruthy();
  expect(one.getByText('2.0 GiB of 8.0 GiB')).toBeTruthy();
  expect(one.getByText('1.5 of 8 threads')).toBeTruthy();

  const two = within(screen.getByRole('region', { name: 'two' }));
  expect(two.getByText('Waiting for a job')).toBeTruthy();
  expect(two.getByText('50 MiB')).toBeTruthy();
  expect(two.getByText('Last: test, failed 3 min ago')).toBeTruthy();
  expect(two.getByRole('link', { name: 'Log of two' }).getAttribute('href')).toBe(
    '/logs?unit=actions.runner.example.two.service',
  );
});

test('the recent jobs have their result', async () => {
  await open(state);

  const table = within(screen.getByRole('table', { name: 'Recent jobs' }));
  const row = within(table.getByRole('row', { name: /test/ }));
  expect(row.getByRole('cell', { name: '20 s' })).toBeTruthy();
  expect(row.getByText('Failed')).toBeTruthy();
});

test('a runner that needs attention is named', async () => {
  const stopped = { ...idle, status: 'stopped', memory_bytes: null };
  await open({ ...state, runners: [{ ...busy, memory_kills: 2 }, stopped] });

  expect(screen.getByText('Stopped: two')).toBeTruthy();
  expect(screen.getByText('Reached the memory limit: one')).toBeTruthy();
  expect(screen.queryByText(/Not connected to GitHub/)).toBeNull();
});

test('a lost connection is not shown as a stopped runner', async () => {
  await open({ ...state, runners: [{ ...idle, status: 'offline' }] });

  expect(screen.getByText('Not connected to GitHub: two')).toBeTruthy();
  expect(screen.queryByText(/^Stopped/)).toBeNull();
});

test('a server without runners does not offer the page', async () => {
  fakeServer({ 'GET /api/session': () => json({ ...session, has_runners: false }) });
  await open({ ...state, runners: [], jobs: [] });

  expect(pageStatus()).toBe('No runner is set up');
  expect(screen.queryByRole('link', { name: 'Runners' })).toBeNull();
});

test('times are short', () => {
  expect(formatDuration(9)).toBe('9 s');
  expect(formatDuration(649)).toBe('10 min 49 s');
  expect(formatDuration(3_900)).toBe('1 h 5 min');
  expect(formatAgo(5)).toBe('just now');
  expect(formatAgo(7_300)).toBe('2 h ago');
  expect(formatAgo(200_000)).toBe('2 d ago');
});
