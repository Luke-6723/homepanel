import type { ReactNode } from 'react';

interface PageTitleProps {
  area: string;
  /** The situation in a few words. Left out when it only repeats the area's name. */
  children: ReactNode;
  /** The main thing to do on this page. */
  action?: ReactNode;
}

export function PageTitle({ area, children, action }: PageTitleProps): ReactNode {
  return (
    <header className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3">
      <title>{`${area} - homepanel`}</title>
      <div>
        <h1 className="text-2xl leading-tight font-semibold tracking-tight">{area}</h1>
        {children !== area && (
          <p data-slot="page-status" className="mt-1 text-sm text-muted-foreground">
            {children}
          </p>
        )}
      </div>
      {action}
    </header>
  );
}
