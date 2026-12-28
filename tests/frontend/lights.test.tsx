import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, expect, test } from 'vitest';

import { App } from '../../web/src/App';
import { fakeServer, json, refusal, session } from './fakeServer';
import { pageStatus } from './pageStatus';

const steady = { is_on: true, effect: 'steady', color: '#2f6bff', brightness_percent: 80 };

const state = {
  has_controller: true,
  choice: steady,
  min_brightness_percent: 10,
  fault: null,
};

type Handlers = Parameters<typeof fakeServer>[0];

function serve(answer: unknown, extra: Handlers = {}): unknown[] {
  const choices: unknown[] = [];
  fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/lights': () => json(answer),
    'PUT /api/lights': (body: unknown) => {
      choices.push(body);
      return json(body);
    },
    ...extra,
  });

  return choices;
}

function open(path = '/lights'): void {
  render(
    <MemoryRouter initialEntries={[path]}>
      <App />
    </MemoryRouter>,
  );
}

function isPressed(name: string): boolean {
  return screen.getByRole('button', { name }).getAttribute('aria-pressed') === 'true';
}

beforeEach(() => {
  localStorage.clear();
});

test('the lights are turned off and on again with the same color', async () => {
  const user = userEvent.setup();
  const choices = serve(state);
  open();
  expect(await screen.findByRole('button', { name: 'Off' })).toBeTruthy();
  expect(pageStatus()).toBe('The lights are on: steady');
  expect(isPressed('On')).toBe(true);
  expect(isPressed('Blue')).toBe(true);

  await user.click(screen.getByRole('button', { name: 'Off' }));
  await waitFor(() => {
    expect(choices).toEqual([{ ...steady, is_on: false }]);
  });
  expect(pageStatus()).toBe('The lights are off');

  await user.click(screen.getByRole('button', { name: 'On' }));
  await waitFor(() => {
    expect(choices[1]).toEqual(steady);
  });
});

test('a choice of color or effect turns the lights on', async () => {
  const user = userEvent.setup();
  const choices = serve({ ...state, choice: { ...steady, is_on: false } });
  open();

  await user.click(await screen.findByRole('button', { name: 'Red' }));
  await waitFor(() => {
    expect(choices).toEqual([{ ...steady, color: '#ff2020' }]);
  });

  await user.click(screen.getByRole('button', { name: 'Color cycle' }));
  await waitFor(() => {
    expect(choices[1]).toEqual({ ...steady, color: '#ff2020', effect: 'color_cycle' });
  });
  expect(screen.queryByRole('slider')).toBeNull();
  expect(pageStatus()).toBe('The lights are on: color cycle');
});

test('moving the slider sends only where it stops', async () => {
  const choices = serve(state);
  open();
  const slider = await screen.findByRole('slider', { name: /Brightness/ });

  for (const value of ['70', '60', '50']) {
    fireEvent.change(slider, { target: { value } });
  }

  expect(screen.getByText('50%')).toBeTruthy();
  await waitFor(() => {
    expect(choices).toEqual([{ ...steady, brightness_percent: 50 }]);
  });
});

test('before the first choice nothing is pressed', async () => {
  serve({ ...state, choice: null });
  open();

  expect(await screen.findByRole('button', { name: 'Off' })).toBeTruthy();
  expect(pageStatus()).toBe('The mainboard controls the lights');
  for (const name of ['Off', 'On', 'Steady', 'Orange']) {
    expect(isPressed(name)).toBe(false);
  }
});

test('a refused choice shows why and goes back', async () => {
  const user = userEvent.setup();
  serve(state, {
    'PUT /api/lights': () => refusal(422, 'tool_failed', 'The lights could not be changed.'),
  });
  open();

  await user.click(await screen.findByRole('button', { name: 'Off' }));

  expect((await screen.findByRole('alert')).textContent).toContain('could not be changed');
  expect(pageStatus()).toBe('The lights are on: steady');
});

test('a choice that failed at the start says so until the next one', async () => {
  const user = userEvent.setup();
  serve({ ...state, fault: 'the light controller did not accept the change' });
  open();
  expect(await screen.findByText(/did not accept the change/)).toBeTruthy();

  await user.click(screen.getByRole('button', { name: 'Off' }));

  expect(screen.queryByText(/did not accept the change/)).toBeNull();
});

test('the navigation has the page only with a light controller', async () => {
  serve(state, { 'GET /api/session': () => json({ ...session, has_lights: false }) });
  open('/more');

  expect((await screen.findAllByRole('link', { name: 'Graphics card' })).length).toBeGreaterThan(0);
  expect(screen.queryByRole('link', { name: 'Lights' })).toBeNull();
});
