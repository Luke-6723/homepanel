import type { ReactNode } from 'react';

/** The heading states the situation. The browser tab names the area. */
export function PageTitle({ area, children }: { area: string; children: ReactNode }): ReactNode {
  return (
    <>
      <title>{`${area} - homepanel`}</title>
      <h1>{children}</h1>
    </>
  );
}
