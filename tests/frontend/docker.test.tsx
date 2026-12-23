import { render, screen, waitFor, within } from '@testing-library/react';
import type { ReactNode } from 'react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes } from 'react-router';
import { beforeEach, expect, test, vi } from 'vitest';

import { DockerPage } from '../../web/src/areas/docker/DockerPage';
import { fakeServer, json } from './fakeServer';
import { pageStatus } from './pageStatus';

type Listener = ((event: { data: string }) => void) | null;

/** Answers each WebSocket with the message that is set up for its path. */
class FakeSocket {
  static answers: Record<string, unknown> = {};
  onmessage: Listener = null;
  onclose: (() => void) | null = null;

  constructor(url: string) {
    const answer = FakeSocket.answers[new URL(url).pathname];
    queueMicrotask(() => {
      if (answer !== undefined) {
        this.onmessage?.({ data: JSON.stringify(answer) });
      }
    });
  }

  close(): void {
    this.onmessage = null;
  }
}

const web = {
  id: '1',
  name: 'media-web-1',
  image: 'example:1',
  stack: 'media',
  status: 'running',
  is_unhealthy: false,
  exit_code: 0,
  error: '',
  started_at: '2026-01-02T03:04:05Z',
  finished_at: null,
  ports: ['8080 to 80/tcp'],
};

const overview = {
  engine: 'ready',
  has_compose: true,
  stacks_folder: '/opt/stacks',
  containers: [web],
  images: [],
  volumes: [{ name: 'media_data', stack: 'media', used_by: [] }],
  networks: [],
  stacks: [
    { name: 'media', path: '/opt/stacks/media/compose.yaml', is_managed: true, file_error: null },
    { name: 'other', path: '/srv/other/compose.yaml', is_managed: false, file_error: null },
  ],
  jobs: [],
};

const detail = {
  name: 'media',
  path: '/opt/stacks/media/compose.yaml',
  text: 'PASS: (hidden)',
  has_hidden_values: true,
  variable_names: ['DB_PASS'],
  volumes: ['media_data', 'media_cache'],
};

const files = {
  text: 'PASS: hunter2',
  variables_text: 'DB_PASS=hunter3\n',
  variables: [{ name: 'DB_PASS', value: 'hunter3' }],
};

const done = (): Response => new Response(null, { status: 204 });

function open(path: string, state: object = overview): void {
  FakeSocket.answers['/api/docker/live'] = state;
  render(
    <MemoryRouter initialEntries={[path]}>
      <DockerPageAtRoute />
    </MemoryRouter>,
  );
}

function DockerPageAtRoute(): ReactNode {
  return (
    <Routes>
      <Route path="docker/*" element={<DockerPage />} />
    </Routes>
  );
}

beforeEach(() => {
  FakeSocket.answers = {};
  vi.stubGlobal('WebSocket', FakeSocket);
});

test('the page states how many containers run and what can be imported', async () => {
  fakeServer({});
  open('/docker');

  await waitFor(() => {
    expect(pageStatus()).toBe('1 of 1 container running');
  });
  const link = screen.getByRole('link', { name: 'Import other' });
  expect(link.getAttribute('href')).toBe('/docker/import-stack?path=%2Fsrv%2Fother%2Fcompose.yaml');
});

test('a container that keeps restarting comes first in the title', async () => {
  fakeServer({});
  open('/docker', { ...overview, containers: [web, { ...web, id: '2', status: 'restarting' }] });

  expect(await screen.findByText('1 container needs attention')).toBeTruthy();
  expect(screen.getByText('Keeps restarting')).toBeTruthy();
});

test('a stopped engine is explained', async () => {
  fakeServer({});
  open('/docker', { ...overview, engine: 'stopped', containers: [] });

  expect(await screen.findByText('Docker is not running')).toBeTruthy();
  expect(screen.getByRole('link', { name: 'Services' })).toBeTruthy();
});

test('a missing engine offers to install it', async () => {
  fakeServer({});
  open('/docker', { ...overview, engine: 'missing', containers: [] });

  expect(await screen.findByText('Docker is not installed')).toBeTruthy();
  expect(await screen.findByRole('button', { name: /Install/ })).toBeTruthy();
});

test('a container can be stopped, and only a stopped one removed', async () => {
  const user = userEvent.setup();
  let body: unknown;
  fakeServer({
    'POST /api/docker/containers/media-web-1': (sent) => {
      body = sent;
      return done();
    },
  });
  open('/docker');

  await user.click(await screen.findByRole('button', { name: 'Actions for media-web-1' }));
  const stop = await screen.findByRole('menuitem', { name: 'Stop' });
  expect(screen.queryByRole('menuitem', { name: 'Remove' })).toBeNull();
  await user.click(stop);

  expect(body).toEqual({ change: 'stop' });

});

test('removing a volume needs its name', async () => {
  const user = userEvent.setup();
  let body: unknown;
  fakeServer({
    'POST /api/docker/volumes/media_data/remove': (sent) => {
      body = sent;
      return done();
    },
  });
  open('/docker/volumes');

  await user.click(await screen.findByRole('button', { name: 'Actions for media_data' }));
  await user.click(await screen.findByRole('menuitem', { name: 'Remove' }));
  const dialog = within(await screen.findByRole('dialog'));
  await user.click(dialog.getByRole('button', { name: 'Remove volume' }));
  expect(body).toBeUndefined();
  await user.type(dialog.getByRole('textbox'), 'media_data{Enter}');

  expect(body).toEqual({ typed: 'media_data' });
});

test('values stay hidden until they are edited and shown', async () => {
  const user = userEvent.setup();
  let body: unknown;
  fakeServer({
    'GET /api/docker/stacks/media': () => json(detail),
    'GET /api/docker/stacks/media/files': () => json(files),
    'PUT /api/docker/stacks/media/variables': (sent) => {
      body = sent;
      return done();
    },
  });
  open('/docker/stacks/media');

  await user.click(await screen.findByRole('button', { name: 'Edit environment values' }));
  const value = await screen.findByLabelText('Value of DB_PASS');
  expect(value.getAttribute('type')).toBe('password');
  await user.click(screen.getByRole('button', { name: 'Show value of db_pass' }));
  expect(screen.getByLabelText<HTMLTextAreaElement>('Value of DB_PASS').value).toBe('hunter3');
  await user.type(screen.getByLabelText('Value of DB_PASS'), '!');
  await user.click(screen.getByRole('button', { name: 'Save values' }));

  expect(await screen.findByText('Saved. Start the stack to use the change.')).toBeTruthy();
  expect(body).toEqual({
    original: 'DB_PASS=hunter3\n',
    variables: [{ name: 'DB_PASS', value: 'hunter3!' }],
  });
});

test('a compose file changed elsewhere can be loaded again', async () => {
  const user = userEvent.setup();
  let text = 'first';
  fakeServer({
    'GET /api/docker/stacks/media': () => json(detail),
    'GET /api/docker/stacks/media/files': () => json({ ...files, text }),
    'PUT /api/docker/stacks/media/compose': () =>
      json({ code: 'changed_outside', message: 'It changed.', detail: '-first\n+second' }, 409),
  });
  open('/docker/stacks/media');

  await user.click(await screen.findByRole('button', { name: 'Edit compose file' }));
  await user.click(await screen.findByRole('button', { name: 'Save compose file' }));
  expect((await screen.findByRole('alert')).textContent).toContain('+second');
  text = 'second';
  await user.click(screen.getByRole('button', { name: /load the new file/ }));

  await waitFor(() => {
    expect(screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Compose file' }).value).toBe('second');
  });
});

test('removing a stack keeps its volumes unless each is confirmed', async () => {
  const user = userEvent.setup();
  const bodies: unknown[] = [];
  fakeServer({
    'GET /api/docker/stacks/media': () => json(detail),
    'POST /api/docker/stacks/media/remove': (sent) => {
      bodies.push(sent);
      return json({ job: 1 }, 202);
    },
  });
  open('/docker/stacks/media');

  await user.click(await screen.findByRole('button', { name: 'More actions for media' }));
  await user.click(await screen.findByRole('menuitem', { name: 'Remove stack' }));
  let dialog = within(await screen.findByRole('dialog'));
  expect(await dialog.findByText('Its volumes are kept.')).toBeTruthy();
  expect(dialog.getByText(/outside its volumes and mounted folders are lost/)).toBeTruthy();
  await user.click(dialog.getByRole('button', { name: 'Remove stack' }));
  expect(bodies).toHaveLength(0);
  await user.type(dialog.getByRole('textbox'), 'media{Enter}');
  expect(bodies).toEqual([{ volumes: [], typed: 'media' }]);

  await user.click(await screen.findByRole('button', { name: 'More actions for media' }));
  await user.click(await screen.findByRole('menuitem', { name: 'Remove stack' }));
  dialog = within(await screen.findByRole('dialog'));
  await user.click(await dialog.findByLabelText('Also delete its volumes'));
  expect(dialog.getByText('media_data')).toBeTruthy();
  expect(dialog.getByText('media_cache')).toBeTruthy();
  await user.click(dialog.getByRole('button', { name: 'Remove stack' }));
  expect(bodies).toHaveLength(1);
  await user.type(dialog.getByRole('textbox'), 'media{Enter}');
  expect(bodies[1]).toEqual({ volumes: ['media_data', 'media_cache'], typed: 'media' });
});

test('work that is under way is shown with its output', async () => {
  const job = { id: 4, title: 'update stack media', stack: 'media', status: 'running', started_at: 1 };
  FakeSocket.answers['/api/docker/jobs/4/live'] = { ...job, output: 'web Pulling\n' };
  fakeServer({ 'GET /api/docker/stacks/media': () => json(detail) });
  open('/docker/stacks/media', { ...overview, jobs: [job] });

  const output = await screen.findByLabelText<HTMLTextAreaElement>('Output of update stack media');
  expect(output.value).toContain('web Pulling');
  expect(screen.getByRole('button', { name: 'Start' }).getAttribute('aria-disabled')).toBe('true');
});

test('a job that an agent restart cut off is called interrupted', async () => {
  const title = 'remove stack media with volumes media_data';
  const job = { id: 1, title, stack: 'media', status: 'interrupted', started_at: 1 };
  FakeSocket.answers['/api/docker/jobs/1/live'] = { ...job, output: 'The output is lost.\n' };
  fakeServer({ 'GET /api/docker/stacks/media': () => json(detail) });
  const user = userEvent.setup();
  open('/docker', { ...overview, jobs: [job] });

  expect(await screen.findByText('Interrupted')).toBeTruthy();
  expect(screen.getByText(title)).toBeTruthy();
  await user.click(screen.getByRole('link', { name: 'Open media' }));
  expect(await screen.findByText(/^Interrupted, because homepanel stopped/)).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Start' }).getAttribute('aria-disabled')).toBe('false');
});

test('a log is followed', async () => {
  FakeSocket.answers['/api/docker/containers/media-web-1/logs'] = {
    type: 'lines',
    value: ['first', 'second'],
  };
  fakeServer({});
  open('/docker/containers/media-web-1/log');

  const log = await screen.findByLabelText<HTMLTextAreaElement>('Log of media-web-1');
  expect(log.value).toBe('first\nsecond');
});
