import { useId } from 'react';
import type { ReactNode, Ref } from 'react';

import { Card, CardHeader, CardTitle } from './ui/card';

interface SectionProps {
  title: string;
  description?: ReactNode;
  /** What can be done with the whole section. */
  action?: ReactNode;
  /** For giving the heading the focus, when the thing that had it is gone. */
  headingRef?: Ref<HTMLHeadingElement>;
  /** Read out when it changes, for example "The share is saved." */
  status?: ReactNode;
  className?: string;
  /** A table reaches the edges of the card. Put anything else in a `CardPanel`. */
  children: ReactNode;
}

/** A card with a title, which is how every page shows its parts. */
export function Section(props: SectionProps): ReactNode {
  const { title, description, action, headingRef, status, className, children } = props;
  const headingId = useId();

  return (
    <Card aria-labelledby={headingId} className={className}>
      <CardHeader>
        <div className="flex-[1_1_180px]">
          <CardTitle id={headingId} ref={headingRef} tabIndex={-1} className="wrap-anywhere">
            {title}
          </CardTitle>
          {description !== undefined && (
            <p className="text-sm text-muted-foreground">{description}</p>
          )}
        </div>
        {action !== undefined && (
          <div className="flex flex-wrap items-center gap-2">{action}</div>
        )}
      </CardHeader>
      {status !== undefined && (
        <p role="status" className="px-5 text-sm text-success-foreground not-empty:pb-3">
          {status}
        </p>
      )}
      {children}
    </Card>
  );
}
