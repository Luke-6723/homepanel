import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { TerminalConnection } from '../../web/src/areas/terminal/connection';
import type { State } from '../../web/src/areas/terminal/connection';
import { fakeServer, json } from './fakeServer';
import { FakeStream, fakeStreams, streamTo } from './fakeStream';

const RETRY_MS = 2000;

const shown: (() => void)[] = [];
const states: State['status'][] = [];
let calls: string[] = [];
let connection: TerminalConnection;

beforeEach(() => {
  fakeStreams();
  vi.useFakeTimers();
  sessionStorage.clear();
  shown.length = 0;
  states.length = 0;
  calls = fakeServer({ 'POST /api/terminal': () => json({ id: 'new' }) });
  connection = new TerminalConnection(
    {
      size: () => ({ columns: 80, rows: 24 }),
      reset: () => undefined,
      write: (_bytes, onShown) => {
        shown.push(onShown);
      },
    },
    ({ status }) => {
      states.push(status);
    },
  );
});

afterEach(() => {
  connection.stop();
  vi.useRealTimers();
});

async function openNew(): Promise<FakeStream> {
  connection.start();
  await vi.advanceTimersByTimeAsync(0);
  const stream = streamTo('/terminal/new/live');
  stream.say({ type: 'attached', replay_bytes: 0 });
  return stream;
}

test('a new terminal is opened at the size of the screen', async () => {
  const stream = await openNew();

  expect(stream.address).toBe('/terminal/new/live?columns=80&rows=24');
  expect(states).toEqual(['connecting', 'connected']);
});

test('a lost connection returns to the same terminal', async () => {
  const stream = await openNew();

  stream.drop();
  expect(states.at(-1)).toBe('reconnecting');
  await vi.advanceTimersByTimeAsync(RETRY_MS);
  streamTo('/terminal/new/live').say({ type: 'attached', replay_bytes: 0 });

  expect(states.at(-1)).toBe('connected');
  expect(calls.filter((call) => call === 'POST /api/terminal')).toHaveLength(1);
});

test('leaving the page keeps the terminal for the next visit', async () => {
  await openNew();
  connection.stop();
  expect(FakeStream.all).toEqual([]);

  const next = new TerminalConnection(
    { size: () => ({ columns: 80, rows: 24 }), reset: () => undefined, write: () => undefined },
    () => undefined,
  );
  next.start();

  expect(streamTo('/terminal/new/live')).toBeTruthy();
  next.stop();
});

test('a remembered terminal that is gone is replaced by a new one', async () => {
  sessionStorage.setItem('homepanel-terminal', 'old');
  connection.start();

  streamTo('/terminal/old/live').say({ type: 'gone' });
  await vi.advanceTimersByTimeAsync(0);

  expect(streamTo('/terminal/new/live')).toBeTruthy();
  expect(states).not.toContain('gone');
});

test('a terminal taken by another page waits until it is asked back', async () => {
  const stream = await openNew();

  stream.say({ type: 'taken' });
  await vi.advanceTimersByTimeAsync(RETRY_MS * 2);
  expect(states.at(-1)).toBe('taken');
  expect(FakeStream.all).toEqual([]);

  connection.resume();
  expect(streamTo('/terminal/new/live')).toBeTruthy();
});

test('an ended shell is not reopened', async () => {
  const stream = await openNew();

  stream.say({ type: 'ended' });
  await vi.advanceTimersByTimeAsync(RETRY_MS * 2);

  expect(states.at(-1)).toBe('ended');
  expect(FakeStream.all).toEqual([]);
  expect(sessionStorage.getItem('homepanel-terminal')).toBeNull();
});

test('answers to replayed output are not sent as input', () => {
  sessionStorage.setItem('homepanel-terminal', 'old');
  connection.start();
  const stream = streamTo('/terminal/old/live');
  stream.say({ type: 'attached', replay_bytes: 3 });
  stream.say(new ArrayBuffer(3));

  connection.input('answer');
  expect(stream.sent).toEqual([]);

  shown[0]?.();
  connection.input('typed');
  expect(stream.sent).toEqual([
    JSON.stringify({ type: 'received', bytes: 3 }),
    new TextEncoder().encode('typed'),
  ]);
});

test('a large paste is sent in parts the server accepts', async () => {
  const stream = await openNew();

  connection.input('x'.repeat(40_000));

  expect(stream.sent.map((part) => (part as Uint8Array).length)).toEqual([16_384, 16_384, 7232]);
});

test('typing is reported at most every 30 seconds', async () => {
  const stream = await openNew();

  connection.markUsed();
  connection.markUsed();
  expect(stream.sent).toEqual([JSON.stringify({ type: 'used' })]);

  await vi.advanceTimersByTimeAsync(30_000);
  connection.markUsed();
  expect(stream.sent).toHaveLength(2);
});
