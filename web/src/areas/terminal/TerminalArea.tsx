import { Suspense, lazy } from 'react';
import type { ReactNode } from 'react';

import { PageTitle } from '../../components/PageTitle';

/** The terminal is the largest part of the panel, so it is loaded when it is opened. */
const TerminalPage = lazy(async () => {
  const { TerminalPage: page } = await import('./TerminalPage');
  return { default: page };
});

export function TerminalArea(): ReactNode {
  return (
    <Suspense
      fallback={
        <>
          <PageTitle area="Terminal" isLoading />
          <p role="status" className="visually-hidden">
            Loading
          </p>
          <div className="terminal-area">
            <div className="terminal-screen" />
          </div>
        </>
      }
    >
      <TerminalPage />
    </Suspense>
  );
}
