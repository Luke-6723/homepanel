import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { expect, test, vi } from 'vitest';

import { App } from '../../web/src/App';
import { emptyAudit, fakeServer, json, refusal, session } from './fakeServer';
import { pageStatus } from './pageStatus';

const signedOut = (): Response => refusal(401, 'session_required', 'Sign in to continue.');

function open(path = '/'): void {
  render(
    <MemoryRouter initialEntries={[path]}>
      <App />
    </MemoryRouter>,
  );
}

function activeSession(id: number, address: string, isCurrent: boolean): object {
  return {
    id,
    username: 'alice',
    client_address: address,
    created_at: 1_700_000_000,
    last_used_at: 1_700_000_000,
    is_current: isCurrent,
  };
}

test('signing in opens the activity page', async () => {
  const user = userEvent.setup();
  let credentials: unknown;
  fakeServer({
    'GET /api/session': signedOut,
    'POST /api/sign-in': (body) => {
      credentials = body;
      return json(session);
    },
    'GET /api/audit': () => json(emptyAudit),
  });
  open('/activity');

  await user.type(await screen.findByLabelText('Username'), 'alice');
  await user.click(screen.getByLabelText('Password'));
  await user.paste('correct horse');
  await user.keyboard('{Enter}');

  expect(await screen.findByText(/Nothing has happened yet/)).toBeTruthy();
  expect(credentials).toEqual({ username: 'alice', password: 'correct horse' });
});

test('the sign-in form works with password managers', async () => {
  fakeServer({ 'GET /api/session': signedOut });
  open();

  const username = await screen.findByLabelText('Username');
  const password = screen.getByLabelText('Password');

  expect(username.getAttribute('autocomplete')).toBe('username');
  expect(password.getAttribute('autocomplete')).toBe('current-password');
  expect(password.getAttribute('type')).toBe('password');
});

test('a refused sign-in says why and keeps the username', async () => {
  const user = userEvent.setup();
  fakeServer({
    'GET /api/session': signedOut,
    'POST /api/sign-in': () => refusal(401, 'sign_in_failed', 'The username or password is wrong.'),
  });
  open();

  await user.type(await screen.findByLabelText('Username'), 'alice');
  await user.type(screen.getByLabelText('Password'), 'wrong{Enter}');

  const alert = await screen.findByRole('alert');
  expect(alert.textContent).toContain('The username or password is wrong.');
  expect(screen.getByLabelText<HTMLInputElement>('Username').value).toBe('alice');
  expect(document.activeElement).toBe(screen.getByLabelText('Password'));
});

test('a session that ends while the panel is open leads back to sign-in', async () => {
  fakeServer({ 'GET /api/session': () => json(session), 'GET /api/audit': signedOut });
  open('/activity');

  expect(await screen.findByText(/Your session has ended/)).toBeTruthy();
});

test('activity shows each entry in words and loads older ones', async () => {
  const user = userEvent.setup();
  const entry = {
    id: 9,
    at: 1_700_000_000,
    username: null,
    client_address: '192.0.2.1',
    action: 'sign_in',
    target: '',
    result: 'failed',
    detail: 'Unknown user',
  };
  const older = { ...entry, id: 3, username: 'alice', result: 'succeeded', detail: '' };
  fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/audit': () => json({ entries: [entry], has_more: true, failures_last_day: 1 }),
    'GET /api/audit?before=9': () =>
      json({ entries: [older], has_more: false, failures_last_day: 1 }),
  });
  open('/activity');

  expect(await screen.findByText('Sign-in failed for an unknown user')).toBeTruthy();
  expect(pageStatus()).toBe(
    '1 action failed in the last 24 hours',
  );
  await user.click(screen.getByRole('button', { name: 'Show older' }));

  const olderRow = (await screen.findByText('alice signed in')).closest('tr');
  expect(document.activeElement).toBe(olderRow);
  expect(screen.queryByRole('button', { name: 'Show older' })).toBeNull();
});

test('a lost connection is shown and retried', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  let isUp = false;
  fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/audit': () => {
      if (!isUp) {
        throw new TypeError('Failed to fetch');
      }
      return json(emptyAudit);
    },
  });
  open('/activity');

  expect(await screen.findByText('Disconnected')).toBeTruthy();
  isUp = true;
  await vi.advanceTimersByTimeAsync(5000);

  expect(await screen.findByText(/Nothing has happened yet/)).toBeTruthy();
  expect(screen.queryByText('Disconnected')).toBeNull();
  vi.useRealTimers();
});

test('settings change the theme and the idle time', async () => {
  const user = userEvent.setup();
  const changes: unknown[] = [];
  const settings = { session_idle_hours: 12, theme: 'dark' };
  fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/settings': () => json(settings),
    'GET /api/metrics/retention': () => json({ days: 30 }),
    'GET /api/sessions': () => json([activeSession(1, '192.0.2.1', true)]),
    'PATCH /api/settings': (body) => {
      changes.push(body);
      return json(settings);
    },
  });
  open('/settings');

  await user.click(await screen.findByLabelText('Light'));
  const hours = screen.getByLabelText('Hours without use');
  await user.clear(hours);
  await user.type(hours, '24{Enter}');

  expect(await screen.findByText('Saved')).toBeTruthy();
  expect(document.documentElement.dataset.theme).toBe('light');
  expect(changes).toEqual([{ theme: 'light' }, { session_idle_hours: 24 }]);
});

test('a theme that cannot be saved is put back', async () => {
  const user = userEvent.setup();
  fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/settings': () => json({ session_idle_hours: 12, theme: 'dark' }),
    'GET /api/metrics/retention': () => json({ days: 30 }),
    'GET /api/sessions': () => json([]),
    'PATCH /api/settings': () => refusal(500, 'internal', 'Something went wrong.'),
  });
  open('/settings');

  await user.click(await screen.findByLabelText('Light'));

  expect((await screen.findByRole('alert')).textContent).toContain('Something went wrong.');
  expect(document.documentElement.dataset.theme).toBe('dark');
});

test('quick theme choices are saved in order and the last one wins', async () => {
  const user = userEvent.setup();
  const saves: unknown[] = [];
  let refuseFirst = (): void => undefined;
  fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/settings': () => json({ session_idle_hours: 12, theme: 'dark' }),
    'GET /api/metrics/retention': () => json({ days: 30 }),
    'GET /api/sessions': () => json([]),
    'PATCH /api/settings': (body) => {
      saves.push(body);
      if (saves.length > 1) {
        return json({ session_idle_hours: 12, theme: 'system' });
      }
      return new Promise((resolve) => {
        refuseFirst = () => {
          resolve(refusal(500, 'internal', 'Something went wrong.'));
        };
      });
    },
  });
  open('/settings');

  await user.click(await screen.findByLabelText('Light'));
  await user.click(screen.getByLabelText('Follow the system'));
  expect(saves).toEqual([{ theme: 'light' }]);
  refuseFirst();

  await waitFor(() => {
    expect(saves).toEqual([{ theme: 'light' }, { theme: 'system' }]);
  });
  expect(screen.getByLabelText<HTMLInputElement>('Follow the system').checked).toBe(true);
  expect(screen.queryByRole('alert')).toBeNull();
});

test('another session can be ended from settings', async () => {
  const user = userEvent.setup();
  const sessions = [activeSession(1, '192.0.2.1', true), activeSession(2, '192.0.2.2', false)];
  const calls = fakeServer({
    'GET /api/session': () => json(session),
    'GET /api/settings': () => json({ session_idle_hours: 12, theme: 'dark' }),
    'GET /api/metrics/retention': () => json({ days: 30 }),
    'GET /api/sessions': () => json(sessions),
    'DELETE /api/sessions/2': () => {
      sessions.pop();
      return new Response(null, { status: 204 });
    },
  });
  open('/settings');

  const name = 'End the session of alice from 192.0.2.2';
  await user.click(await screen.findByRole('button', { name }));

  await waitFor(() => {
    expect(screen.queryByRole('button', { name })).toBeNull();
  });
  expect(calls).toContain('DELETE /api/sessions/2');
  expect(screen.getByText('The session from 192.0.2.2 has ended.')).toBeTruthy();
});
