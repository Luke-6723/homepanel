import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, expect, test } from 'vitest';

import { App } from '../../web/src/App';
import { withEnds } from '../../web/src/areas/cooling/curve';
import { fakeServer, json, refusal, session } from './fakeServer';
import { fakeStreams, waitForStream } from './fakeStream';
import { pageStatus } from './pageStatus';

const GIB = 1024 ** 3;

const curve = [
  { celsius: 55, percent: 30 },
  { celsius: 70, percent: 60 },
  { celsius: 83, percent: 100 },
];

const state = {
  card: { name: 'Example card', has_fan_control: true },
  problem: null,
  plan: { control: 'card', curve, stops_when_cool: true },
  default_curve: curve,
  limits: {
    min_points: 2,
    max_points: 8,
    min_celsius: 20,
    max_celsius: 85,
    min_percent: 0,
    full_speed_celsius: 88,
  },
  stop_margin_celsius: 5,
  lowest_turning_percent: 20,
  is_controlling: false,
  fault: null,
  reading: {
    celsius: 47,
    memory_used_bytes: GIB,
    memory_total_bytes: 4 * GIB,
    load_percent: 15,
    encoder_percent: 0,
    decoder_percent: 0,
    fan_percent: 0,
  },
  average_celsius: 46.4,
  percent: null,
  programs: [
    { name: 'render', work: ['graphics', 'compute'], memory_bytes: 2 * GIB },
    { name: 'display', work: ['graphics'], memory_bytes: GIB / 4 },
    { name: 'player', work: ['graphics'], memory_bytes: null },
  ],
};

const controlling = {
  ...state,
  plan: { control: 'curve', curve, stops_when_cool: true },
  is_controlling: true,
  percent: 42.2,
  reading: { ...state.reading, fan_percent: 41 },
};

const history = {
  from: 1_700_000_000,
  to: 1_700_003_600,
  seconds_per_point: 60,
  points: [
    {
      at: 1_700_000_000,
      average_celsius: 60,
      highest_celsius: 64,
      fan_percent: 0,
      load_percent: 80,
      memory_used_bytes: 2 * GIB,
    },
  ],
  retention_days: 30,
};

const answers = {
  'GET /api/session': () => json(session),
  'GET /api/graphics/history?range=hour': () => json(history),
};

async function open(message: unknown): Promise<void> {
  render(
    <MemoryRouter initialEntries={['/graphics']}>
      <App />
    </MemoryRouter>,
  );
  await screen.findByRole('heading', { name: 'History' });
  (await waitForStream('/graphics/live')).say(message);
}

function recordPlans(): { plans: unknown[]; handlers: Parameters<typeof fakeServer>[0] } {
  const plans: unknown[] = [];
  const handlers = {
    ...answers,
    'PUT /api/graphics/plan': (body: unknown) => {
      plans.push(body);
      return json(body);
    },
  };

  return { plans, handlers };
}

beforeEach(() => {
  localStorage.clear();
  fakeStreams();
});

test('shows the readings, who controls the fan and the programs', async () => {
  fakeServer(answers);
  await open(state);

  expect(pageStatus()).toBe('Example card. The card controls its fan');
  expect(screen.getByText('47 °C')).toBeTruthy();
  expect(screen.getByText('15%')).toBeTruthy();
  expect(screen.getByText('of 4.0 GiB')).toBeTruthy();
  expect(screen.getByText('Off')).toBeTruthy();
  const programs = screen.getByRole('table', { name: 'Programs that use the graphics card' });
  const rows = within(programs).getAllByRole('row');
  expect(rows[1]?.textContent).toBe('renderGraphics and compute2.0 GiB');
  expect(rows[2]?.textContent).toBe('displayGraphics256 MiB');
  expect(rows[3]?.textContent).toBe('playerGraphicsNo reading');
});

test('history has all four readings, also as a table', async () => {
  const user = userEvent.setup();
  fakeServer(answers);
  await open(state);

  const chart = (await screen.findByRole('heading', { name: 'Fan speed' })).closest('figure');
  if (chart === null) {
    throw new Error('The chart is missing.');
  }
  for (const name of ['Temperature', 'Load', 'Memory']) {
    expect(within(chart).getByRole('heading', { name })).toBeTruthy();
  }
  await user.click(within(chart).getByText(/Show values/));

  const rows = await within(chart).findAllByRole('row');
  expect(rows[1]?.textContent).toContain('64 °C60 °COff80%2.0 GiB');
});

test('the curve is turned on with the choice to stop the fan', async () => {
  const user = userEvent.setup();
  const { plans, handlers } = recordPlans();
  fakeServer(handlers);
  await open(state);

  await user.click(screen.getByLabelText('Stop the fan below the first point'));
  await user.click(screen.getByRole('button', { name: 'Use this curve' }));

  expect(await screen.findByText('Saved')).toBeTruthy();
  expect(plans).toEqual([{ control: 'curve', curve, stops_when_cool: false }]);
});

test('the card can get its fan back', async () => {
  const user = userEvent.setup();
  const { plans, handlers } = recordPlans();
  fakeServer(handlers);
  await open(controlling);
  expect(pageStatus()).toBe('Example card. The fan follows your curve');
  expect(screen.getByText('Set to 42%')).toBeTruthy();

  await user.click(screen.getByRole('button', { name: 'Let the card control it' }));

  await waitFor(() => {
    expect(plans).toEqual([{ control: 'card', curve, stops_when_cool: true }]);
  });
});

test('a refused curve shows the reason', async () => {
  const user = userEvent.setup();
  fakeServer({
    ...answers,
    'PUT /api/graphics/plan': () => refusal(400, 'invalid_input', 'The fan must not slow down.'),
  });
  await open(state);

  await user.click(screen.getByRole('button', { name: 'Use this curve' }));

  expect((await screen.findByRole('alert')).textContent).toContain('The fan must not slow down.');
});

test('a card that cannot be read says why', async () => {
  fakeServer(answers);
  await open({
    ...state,
    card: null,
    reading: null,
    problem: 'Restart the server to use the new driver.',
    fault: 'The fan keeps its last speed.',
    programs: [],
  });

  expect(pageStatus()).toBe('The graphics card cannot be read');
  expect(screen.getByText(/Restart the server/)).toBeTruthy();
  expect(screen.getByText(/keeps its last speed/)).toBeTruthy();
  expect(screen.queryByRole('heading', { name: 'Fan curve' })).toBeNull();
});

test('a card without fan control has no curve', async () => {
  fakeServer(answers);
  await open({
    ...state,
    card: { name: 'Example card', has_fan_control: false },
    reading: { ...state.reading, fan_percent: null },
  });

  expect(pageStatus()).toBe('Example card');
  expect(screen.queryByRole('heading', { name: 'Fan curve' })).toBeNull();
  expect(screen.queryByText('Fan')).toBeNull();
});

test('the navigation has the page only on a server with a card', async () => {
  fakeServer({ ...answers, 'GET /api/session': () => json({ ...session, has_graphics_card: false }) });
  render(
    <MemoryRouter initialEntries={['/more']}>
      <App />
    </MemoryRouter>,
  );

  expect((await screen.findAllByRole('link', { name: 'Cooling' })).length).toBeGreaterThan(0);
  expect(screen.queryByRole('link', { name: 'Graphics card' })).toBeNull();
});

test('a fan that stops when it is cool is drawn at zero up to the first point', () => {
  expect(withEnds(curve, true).slice(0, 3)).toEqual([
    { celsius: 20, percent: 0 },
    { celsius: 55, percent: 0 },
    { celsius: 55, percent: 30 },
  ]);
  expect(withEnds(curve)[0]).toEqual({ celsius: 20, percent: 30 });
});
