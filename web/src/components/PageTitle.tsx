import { ArrowLeft } from 'lucide-react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { Skeleton } from './Skeleton';

interface PageTitleProps {
  area: string;
  /** What the page is about, when that is one thing in the area, for example one stack. */
  title?: string;
  /** Where such a page belongs. */
  back?: string;
  /** The situation in a few words. Left out when it only repeats the title. */
  children?: ReactNode;
  /** The situation is not known yet. A grey bar keeps its place. */
  isLoading?: boolean;
  /** The main thing to do on this page. */
  action?: ReactNode;
}

export function PageTitle(props: PageTitleProps): ReactNode {
  const { area, title = area, back, children = title, isLoading = false, action } = props;
  const documentTitle = [...new Set([title, area, 'homepanel'])].join(' - ');

  return (
    <header className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3">
      <title>{documentTitle}</title>
      <div className="wrap-anywhere">
        {back !== undefined && (
          <Link
            to={back}
            data-slot="back-link"
            className="mb-1.5 inline-flex min-h-7 items-center gap-1.5 rounded-md text-sm font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring max-sm:min-h-11"
          >
            <ArrowLeft className="size-4" />
            Back to {area}
          </Link>
        )}
        <h1 className="text-2xl leading-tight font-semibold tracking-tight">{title}</h1>
        {isLoading && (
          <p className="loading mt-1 py-[3px]">
            <Skeleton className="w-44" />
          </p>
        )}
        {!isLoading && children !== title && (
          <p data-slot="page-status" className="mt-1 text-sm text-muted-foreground">
            {children}
          </p>
        )}
      </div>
      {action}
    </header>
  );
}
