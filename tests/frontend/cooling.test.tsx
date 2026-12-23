import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, expect, test } from 'vitest';

import { App } from '../../web/src/App';
import { movePoint, percentAt } from '../../web/src/areas/cooling/curve';
import { fakeServer, json, refusal, session } from './fakeServer';
import { fakeStreams, waitForStream } from './fakeStream';
import { pageStatus } from './pageStatus';

const curve = [
  { celsius: 45, percent: 30 },
  { celsius: 60, percent: 45 },
  { celsius: 82, percent: 100 },
];

const limits = {
  min_points: 2,
  max_points: 8,
  min_celsius: 20,
  max_celsius: 85,
  min_percent: 20,
  full_speed_celsius: 88,
};

const fan = { id: 'chip.1/pwm1', name: 'Fan 1 (chip)', rpm: 1265 };

const state = {
  plan: { control: 'firmware', curve, fan_id: null },
  default_curve: curve,
  firmware_curve: null,
  limits,
  fans: [fan, { id: 'chip.1/pwm2', name: 'Fan 2 (chip)', rpm: 0 }],
  fan_id: fan.id,
  is_controlling: false,
  fault: null,
  celsius: 61.2,
  average_celsius: 47.6,
  percent: null,
};

const controlling = {
  ...state,
  plan: { control: 'curve', curve, fan_id: fan.id },
  is_controlling: true,
  percent: 32.4,
};

const history = {
  from: 1_700_000_000,
  to: 1_700_000_600,
  seconds_per_point: 2,
  points: [
    { at: 1_700_000_000, average_celsius: 45, highest_celsius: 50, rpm: 1200 },
    { at: 1_700_000_001, average_celsius: 46, highest_celsius: 68, rpm: 1210 },
    { at: 1_700_000_100, average_celsius: 46, highest_celsius: null, rpm: null },
  ],
  retention_days: 30,
};

const answers = {
  'GET /api/session': () => json(session),
  'GET /api/cooling/history?range=recent': () => json(history),
};

async function open(message: unknown): Promise<void> {
  render(
    <MemoryRouter initialEntries={['/cooling']}>
      <App />
    </MemoryRouter>,
  );
  await screen.findByRole('heading', { name: 'Temperature and fan speed' });
  (await waitForStream('/cooling/live')).say(message);
}

function heading(): string | null {
  return pageStatus();
}

beforeEach(() => {
  fakeStreams();
});

test('shows the temperature, the fan and who controls it', async () => {
  fakeServer(answers);
  await open(state);

  expect(heading()).toBe('The firmware controls the fan');
  expect(screen.getByText('61 °C')).toBeTruthy();
  expect(screen.getByText('48 °C averaged')).toBeTruthy();
  expect(screen.getByText('1,265 RPM')).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Use firmware control' })).toBeNull();
  expect(screen.queryByLabelText('Fan that cools the processor')).toBeNull();
});

test('history has temperature and fan speed on one time axis and as a table', async () => {
  const user = userEvent.setup();
  fakeServer(answers);
  await open(state);

  const chart = (await screen.findByRole('heading', { name: 'Fan speed' })).closest('figure');
  if (chart === null) {
    throw new Error('The chart is missing.');
  }
  expect(within(chart).getByRole('heading', { name: 'Processor temperature' })).toBeTruthy();
  await user.click(within(chart).getByText(/Show values/));

  const rows = await within(chart).findAllByRole('row');
  expect(rows).toHaveLength(4);
  expect(rows[2]?.textContent).toContain('68 °C46 °C1,210 RPM');
  expect(rows[1]?.textContent).toContain('No reading');
});

test('a changed curve is saved, and the default can be brought back', async () => {
  const user = userEvent.setup();
  const plans: unknown[] = [];
  fakeServer({
    ...answers,
    'PUT /api/cooling/plan': (body) => {
      plans.push(body);
      return json(body);
    },
  });
  await open(state);

  const speed = screen.getByLabelText('Fan speed of point 2 in %');
  await user.clear(speed);
  await user.type(speed, '55');
  await user.click(screen.getByRole('button', { name: 'Use this curve' }));
  expect(await screen.findByText('Saved')).toBeTruthy();
  const changed = [curve[0], { celsius: 60, percent: 55 }, curve[2]];
  expect(plans).toEqual([{ control: 'curve', curve: changed, fan_id: fan.id }]);

  await user.click(screen.getByRole('button', { name: 'Back to default' }));
  expect(speed).toHaveProperty('value', '45');
  expect(plans).toHaveLength(1);
});

test('the firmware can get the fan back', async () => {
  const user = userEvent.setup();
  const plans: unknown[] = [];
  fakeServer({
    ...answers,
    'PUT /api/cooling/plan': (body) => {
      plans.push(body);
      return json(body);
    },
  });
  await open(controlling);
  expect(heading()).toBe('The fan follows your curve');
  expect(screen.getByText('Set to 32%')).toBeTruthy();

  await user.click(screen.getByRole('button', { name: 'Use firmware control' }));

  await waitFor(() => {
    expect(plans).toEqual([{ control: 'firmware', curve, fan_id: fan.id }]);
  });
});

test('a refused curve shows the reason', async () => {
  const user = userEvent.setup();
  fakeServer({
    ...answers,
    'PUT /api/cooling/plan': () => refusal(400, 'invalid_input', 'The fan must not slow down.'),
  });
  await open(state);

  await user.click(screen.getByRole('button', { name: 'Use this curve' }));

  expect((await screen.findByRole('alert')).textContent).toContain('The fan must not slow down.');
});

test('a fault says that the firmware has the fan and why', async () => {
  fakeServer(answers);
  await open({
    ...controlling,
    is_controlling: false,
    percent: null,
    fault: 'The fan stopped turning.',
  });

  expect(heading()).toBe('The firmware controls the fan');
  expect(screen.getByText(/The fan stopped turning/)).toBeTruthy();
});

test('with several turning fans the user chooses one', async () => {
  fakeServer(answers);
  await open({ ...state, fan_id: null, fans: [fan, { ...fan, id: 'chip.1/pwm2', name: 'Fan 2' }] });

  const choice = screen.getByLabelText('Fan that cools the processor');
  expect(within(choice).getAllByRole('option')).toHaveLength(3);
  expect(choice).toHaveProperty('required', true);
});

test('without a fan controller the page says so and still shows temperatures', async () => {
  fakeServer(answers);
  await open({ ...state, fans: [], fan_id: null });

  expect(heading()).toBe('No fan can be controlled');
  expect(screen.getByText('61 °C')).toBeTruthy();
  expect(await screen.findByRole('heading', { name: 'Processor temperature' })).toBeTruthy();
  expect(screen.queryByRole('heading', { name: 'Fan speed' })).toBeNull();
  expect(screen.queryByRole('heading', { name: 'Fan curve' })).toBeNull();
});

test('a dragged point stays between its neighbours and the last at full speed', () => {
  expect(movePoint(curve, 1, { celsius: 90, percent: 10 }, limits)[1]).toEqual({
    celsius: 81,
    percent: 30,
  });
  expect(movePoint(curve, 2, { celsius: 99, percent: 50 }, limits)[2]).toEqual({
    celsius: 85,
    percent: 100,
  });
  expect(percentAt(curve, 52.5)).toBeCloseTo(37.5);
  expect(percentAt(curve, 95)).toBe(100);
});
