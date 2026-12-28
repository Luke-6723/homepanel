import { cleanup, configure } from '@testing-library/react';
import { afterEach, vi } from 'vitest';

// The first render of a file takes longer than the usual second on a busy machine.
configure({ asyncUtilTimeout: 4000 });

vi.stubGlobal('matchMedia', () => new EventTarget());
vi.stubGlobal('scrollTo', () => undefined);

/** Reports once, when it starts. Elements have no size here unless a test gives them one. */
class FakeResizeObserver implements ResizeObserver {
  readonly #callback: ResizeObserverCallback;

  constructor(callback: ResizeObserverCallback) {
    this.#callback = callback;
  }

  observe(): void {
    this.#callback([], this);
  }

  unobserve(): void {
    // Nothing is watched.
  }

  disconnect(): void {
    // Nothing is watched.
  }
}

vi.stubGlobal('ResizeObserver', FakeResizeObserver);

afterEach(() => {
  cleanup();
  localStorage.clear();
  sessionStorage.clear();
});
