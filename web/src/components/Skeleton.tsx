import type { ReactNode } from 'react';

import { Card } from './ui/card';
import { cn } from './ui/cn';

const ROWS_WITHOUT_HEIGHT = 4;
/** Enough for a tall screen. What does not fit is cut off. */
const rows = Array.from({ length: 24 }, (_, index) => index);
const widths = ['w-2/5', 'w-1/3', 'w-1/2', 'w-1/4'];

/** A grey bar in the place of a text. */
export function Skeleton({ className }: { className?: string }): ReactNode {
  return <span className={cn('block h-3.5 max-w-full rounded-md bg-accent', className)} />;
}

/** The rows of a table or list. */
export function RowsSkeleton({ className }: { className?: string }): ReactNode {
  return (
    <div className={cn('overflow-hidden', className)}>
      {rows.map((row) => (
        <div
          key={row}
          className={cn(
            'flex h-16 items-center justify-between gap-4 border-t px-5',
            row >= ROWS_WITHOUT_HEIGHT && 'hidden group-data-remembered/loading:flex',
          )}
        >
          <Skeleton className={widths[row % widths.length] ?? ''} />
          <Skeleton className="w-16" />
        </div>
      ))}
    </div>
  );
}

/** A card with a title. The rows are left out for a form or a chart. */
export function CardSkeleton(props: { hasRows?: boolean; className?: string }): ReactNode {
  const { hasRows = true, className } = props;

  return (
    <Card className={cn('overflow-hidden', className)}>
      <div className="flex h-14 shrink-0 items-center px-5">
        <Skeleton className="w-32" />
      </div>
      {hasRows && <RowsSkeleton />}
    </Card>
  );
}
