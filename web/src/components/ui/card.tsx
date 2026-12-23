// Adapted from coss ui, see LICENSE in this folder.
import type { ComponentProps, ReactElement } from 'react';

import { cn } from './cn';

export function Card({ className, ...props }: ComponentProps<'section'>): ReactElement {
  return (
    <section
      data-slot="card"
      className={cn(
        'relative flex min-w-0 flex-col rounded-2xl border bg-card text-card-foreground shadow-sm/5 before:pointer-events-none before:absolute before:inset-0 before:rounded-[calc(var(--radius-2xl)-1px)] before:shadow-[0_1px_--theme(--color-black/4%)] dark:before:shadow-[0_-1px_--theme(--color-white/7%)]',
        className,
      )}
      {...props}
    />
  );
}

/** The title on the left, what can be done on the right. */
export function CardHeader({ className, ...props }: ComponentProps<'div'>): ReactElement {
  return (
    <div
      data-slot="card-header"
      className={cn(
        'flex min-h-14 flex-wrap items-center justify-between gap-x-4 gap-y-2 px-5 py-3',
        className,
      )}
      {...props}
    />
  );
}

export function CardTitle({ className, children, ...props }: ComponentProps<'h2'>): ReactElement {
  return (
    <h2 data-slot="card-title" className={cn('text-[15px] font-semibold', className)} {...props}>
      {children}
    </h2>
  );
}

export function CardPanel({ className, ...props }: ComponentProps<'div'>): ReactElement {
  return <div data-slot="card-panel" className={cn('px-5 pb-5', className)} {...props} />;
}
