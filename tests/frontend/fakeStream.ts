import { act, waitFor } from '@testing-library/react';
import { vi } from 'vitest';

/** Stands in for the server's end of one live stream. */
export class FakeStream {
  static readonly OPEN = 1;
  static all: FakeStream[] = [];

  onopen: (() => void) | null = null;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onclose: (() => void) | null = null;
  readonly readyState = FakeStream.OPEN;
  readonly sent: unknown[] = [];
  readonly address: string;

  constructor(url: string) {
    this.address = url.replace(/^.*\/api/, '');
    FakeStream.all.push(this);
  }

  send(message: unknown): void {
    this.sent.push(message);
  }

  close(): void {
    FakeStream.all = FakeStream.all.filter((stream) => stream !== this);
  }

  /** What the server says. Anything but bytes is sent as JSON. */
  say(message: unknown): void {
    let data = message;
    if (!(message instanceof ArrayBuffer)) {
      data = JSON.stringify(message);
    }
    act(() => {
      this.onmessage?.({ data });
    });
  }

  drop(): void {
    this.close();
    act(() => {
      this.onclose?.();
    });
  }
}

export function fakeStreams(): void {
  FakeStream.all = [];
  vi.stubGlobal('WebSocket', FakeStream);
}

export function streamTo(path: string): FakeStream {
  const stream = FakeStream.all.find(({ address }) => address.split('?')[0] === path);
  if (stream === undefined) {
    throw new Error(`Nothing is connected to ${path}.`);
  }

  return stream;
}

/** Waits, because a page connects just after its first text is on the screen. */
export async function waitForStream(path: string): Promise<FakeStream> {
  return waitFor(() => streamTo(path));
}
