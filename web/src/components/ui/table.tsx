// Adapted from coss ui, see LICENSE in this folder.
import type { ComponentProps, ReactElement } from 'react';

import { cn } from './cn';

export function Table({ className, ...props }: ComponentProps<'table'>): ReactElement {
  return <table data-slot="table" className={cn('w-full text-sm', className)} {...props} />;
}

export function TableRow({ className, ...props }: ComponentProps<'tr'>): ReactElement {
  return (
    <tr
      data-slot="table-row"
      className={cn('border-t transition-colors hover:bg-muted', className)}
      {...props}
    />
  );
}

/** A column heading. */
export function TableHead({ className, children, ...props }: ComponentProps<'th'>): ReactElement {
  return (
    <th
      data-slot="table-head"
      scope="col"
      className={cn(
        'h-10 border-t bg-muted px-3 text-left text-xs font-medium text-muted-foreground first:pl-5 last:pr-5',
        className,
      )}
      {...props}
    >
      {children}
    </th>
  );
}

const cellClasses = 'px-3 py-3 text-left align-middle first:pl-5 last:pr-5';

/** The cell that names the row. */
export function TableRowHead({ className, children, ...props }: ComponentProps<'th'>): ReactElement {
  return (
    <th
      data-slot="table-row-head"
      scope="row"
      className={cn(cellClasses, 'font-medium wrap-anywhere', className)}
      {...props}
    >
      {children}
    </th>
  );
}

export function TableCell({ className, ...props }: ComponentProps<'td'>): ReactElement {
  return <td data-slot="table-cell" className={cn(cellClasses, className)} {...props} />;
}
