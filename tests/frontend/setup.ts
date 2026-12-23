import { cleanup } from '@testing-library/react';
import { afterEach, vi } from 'vitest';

vi.stubGlobal('matchMedia', () => new EventTarget());
vi.stubGlobal('scrollTo', () => undefined);

afterEach(() => {
  cleanup();
  localStorage.clear();
});
