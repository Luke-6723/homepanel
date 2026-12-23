import { Suspense, lazy } from 'react';
import type { ReactNode } from 'react';

/** The terminal is the largest part of the panel, so it is loaded when it is opened. */
const TerminalPage = lazy(async () => {
  const { TerminalPage: page } = await import('./TerminalPage');
  return { default: page };
});

export function TerminalArea(): ReactNode {
  return (
    <Suspense
      fallback={
        <p role="status" className="text-sm text-muted-foreground">
          Loading
        </p>
      }
    >
      <TerminalPage />
    </Suspense>
  );
}
