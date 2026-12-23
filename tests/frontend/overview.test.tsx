import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, expect, test, vi } from 'vitest';

import { App } from '../../web/src/App';
import { fakeServer, json, session } from './fakeServer';
import { pageStatus } from './pageStatus';

/** Stands in for the server's end of every live stream, by path. */
class FakeSocket {
  static open: FakeSocket[] = [];

  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  readonly path: string;

  constructor(url: string) {
    this.path = new URL(url).pathname;
    FakeSocket.open.push(this);
  }

  close(): void {
    FakeSocket.open = FakeSocket.open.filter((socket) => socket !== this);
  }
}

const problem = {
  kind: 'temperature',
  subject: 'processor',
  severity: 'warning',
  title: 'The processor is too hot',
  detail: 'It averaged 90 °C for a minute.',
};

const live = {
  uptime_seconds: 90_000,
  processor_threads: 8,
  processor_percent: 12.4,
  memory_used_bytes: 4 * 1024 ** 3,
  memory_total_bytes: 16 * 1024 ** 3,
  network_received: 1_500_000,
  network_sent: 2000,
  disk_read: 0,
  disk_written: 0,
  temperatures: [{ part: 'processor', celsius: 45.4 }],
};

const averages = {
  processor_percent: 10,
  memory_percent: 25,
  network_received: 100,
  network_sent: 50,
  disk_read: 0,
  disk_written: 0,
  processor_celsius: null,
};

const disk = {
  name: 'sda',
  model: 'Example Disk',
  serial: null,
  size: 1000,
  is_rotational: true,
  contents: [],
  refusal: null,
  health: { is_asleep: false, failed_reads: 0, are_sectors_acknowledged: false, reading: null },
};

const storage = {
  disks: [disk],
  filesystems: [],
  pools: [],
  degraded_raids: [],
  preparation: null,
  can_read_health: true,
};

const docker = {
  engine: 'ready',
  has_compose: true,
  stacks_folder: '/srv/stacks',
  containers: [],
  images: [],
  volumes: [],
  networks: [],
  stacks: [{ name: 'media', path: null, is_managed: true, file_error: 'The file is broken.' }],
  jobs: [],
};

const history = {
  from: 1_700_000_000,
  to: 1_700_003_600,
  seconds_per_point: 300,
  points: [
    { at: 1_700_000_000, ...averages },
    { at: 1_700_000_300, ...averages },
    { at: 1_700_003_000, ...averages, processor_percent: 77 },
  ],
  summary: { average: averages, highest: { ...averages, processor_percent: 77 } },
  retention_days: 30,
};

function send(path: string, message: unknown): void {
  act(() => {
    for (const socket of FakeSocket.open.filter((candidate) => candidate.path === path)) {
      socket.onmessage?.({ data: JSON.stringify(message) });
    }
  });
}

function open(path: string): void {
  render(
    <MemoryRouter initialEntries={[path]}>
      <App />
    </MemoryRouter>,
  );
}

/**
 * The page connects its streams just after its first text is on the screen. What is sent
 * before that reaches only the navigation. Only this page follows the live readings.
 */
async function openOverview(path: string): Promise<void> {
  open(path);
  await waitFor(() => {
    expect(FakeSocket.open.map((socket) => socket.path)).toContain('/api/metrics/live');
  });
}

beforeEach(() => {
  FakeSocket.open = [];
  vi.stubGlobal('WebSocket', FakeSocket);
});

test('problems come before the readings and are counted in the navigation', async () => {
  fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/metrics/history?range=day': () => json(history),
    'GET /api/metrics/history?range=hour': () => json(history),
    'GET /api/storage': () => json(storage),
  });
  await openOverview('/');

  send('/api/metrics/problems/live', [problem]);
  send('/api/metrics/live', live);

  expect(pageStatus()).toBe('1 thing needs attention');
  const row = screen.getByText('The processor is too hot');
  const reading = screen.getByText('12%');
  expect(row.compareDocumentPosition(reading)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  expect(screen.getByText('Warning')).toBeTruthy();
  expect(screen.getAllByRole('link', { name: 'Overview 1 problem' })).toBeTruthy();
  expect(screen.getByText('4.0 GiB of 16.0 GiB')).toBeTruthy();
  expect(screen.getByText('1.5 MB/s')).toBeTruthy();
  expect(screen.getByText('1 day 1 h')).toBeTruthy();
  expect(screen.getByText('45 °C')).toBeTruthy();
});

test('disks and Docker stacks are listed with their state', async () => {
  fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/metrics/history?range=day': () => json(history),
    'GET /api/metrics/history?range=hour': () => json(history),
    'GET /api/storage': () => json(storage),
  });
  await openOverview('/overview');

  send('/api/docker/live', docker);

  const disks = within(await screen.findByRole('region', { name: 'Disks' }));
  expect(await disks.findByText('Example Disk')).toBeTruthy();
  expect(disks.getByText('Not read yet')).toBeTruthy();
  const stacks = within(screen.getByRole('region', { name: 'Docker' }));
  expect(stacks.getByText('media')).toBeTruthy();
  expect(stacks.getByText('Needs attention')).toBeTruthy();
});

test('an empty list says that nothing needs attention', async () => {
  fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/metrics/history?range=day': () => json(history),
    'GET /api/metrics/history?range=hour': () => json(history),
    'GET /api/storage': () => json(storage),
  });
  await openOverview('/overview');
  expect(pageStatus()).toBeNull();

  send('/api/metrics/problems/live', []);

  expect(pageStatus()).toBe('Nothing needs attention');
});

test('a lost connection is reported once and takes back the all-clear', async () => {
  fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/metrics/history?range=day': () => json(history),
    'GET /api/metrics/history?range=hour': () => json(history),
    'GET /api/storage': () => json(storage),
  });
  await openOverview('/overview');
  send('/api/metrics/problems/live', []);

  act(() => {
    for (const socket of FakeSocket.open) {
      socket.onclose?.();
    }
  });

  expect(pageStatus()).toBeNull();
  expect(screen.getAllByText('Disconnected')).toHaveLength(1);
});

test('history has another range, a gap where readings are missing and a table', async () => {
  const user = userEvent.setup();
  const calls = fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/metrics/history?range=day': () => json(history),
    'GET /api/metrics/history?range=hour': () => json({ ...history, points: [], summary: null }),
    'GET /api/storage': () => json(storage),
  });
  open('/overview');

  const chart = (await screen.findByRole('heading', { name: 'Processor' })).closest('figure');
  if (chart === null) {
    throw new Error('The chart is missing.');
  }
  expect(chart.querySelector('figcaption')?.textContent).toContain('average 10%, peak 77%');
  const line = chart.querySelector('.line-first')?.getAttribute('d') ?? '';
  expect(line.match(/M/g)).toHaveLength(2);
  expect(screen.queryByRole('heading', { name: 'Processor temperature' })).toBeNull();

  await user.click(within(chart).getByText(/Show values/));
  const rows = await within(chart).findAllByRole('row');
  expect(rows).toHaveLength(4);
  expect(rows[1]?.textContent).toContain('77%');

  expect(screen.queryByRole('option', { name: 'Last 12 months' })).toBeNull();
  await user.selectOptions(screen.getByLabelText('Period'), 'Last hour');
  expect(await screen.findByText(/There is no history for this period yet/)).toBeTruthy();
  expect(calls).toContain('GET /api/metrics/history?range=hour');
});

test('keeping history for a shorter time needs typed confirmation', async () => {
  const user = userEvent.setup();
  const changes: unknown[] = [];
  fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/settings': () => json({ session_idle_hours: 12, theme: 'dark' }),
    'GET /api/sessions': () => json([]),
    'GET /api/metrics/retention': () => json({ days: 30 }),
    'PUT /api/metrics/retention': (body) => {
      changes.push(body);
      return json({ days: [60, 7][changes.length - 1] });
    },
  });
  open('/settings');

  const days = await screen.findByLabelText('Days to keep');
  await user.clear(days);
  await user.type(days, '60{Enter}');
  expect(await screen.findByText('Saved')).toBeTruthy();
  await user.clear(days);
  await user.type(days, '7{Enter}');
  expect(changes).toHaveLength(1);
  await user.type(screen.getByLabelText(/to confirm/), '7 days{Enter}');

  await waitFor(() => {
    expect(changes).toEqual([
      { days: 60, confirmation: null },
      { days: 7, confirmation: '7 days' },
    ]);
  });
});
