// Adapted from coss ui, see LICENSE in this folder.
import { cva } from 'class-variance-authority';
import type { VariantProps } from 'class-variance-authority';
import type { ComponentProps, ReactElement } from 'react';

import { cn } from './cn';

const badgeVariants = cva(
  'inline-flex h-5.5 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-full border px-2 text-xs font-medium',
  {
    defaultVariants: { variant: 'neutral' },
    variants: {
      variant: {
        neutral: 'border-border bg-muted text-muted-foreground',
        info: 'border-link/25 bg-link/12 text-link',
        success: 'border-success/20 bg-success/12 text-success-foreground',
        warning: 'border-warning/20 bg-warning/12 text-warning-foreground',
        error: 'border-destructive/30 bg-destructive/16 text-destructive-foreground',
      },
    },
  },
);

type BadgeProps = ComponentProps<'span'> & VariantProps<typeof badgeVariants>;

export type BadgeVariant = NonNullable<BadgeProps['variant']>;

/** The colour never stands alone: the text names the status. */
export function Badge({ className, variant, children, ...props }: BadgeProps): ReactElement {
  return (
    <span data-slot="badge" className={cn(badgeVariants({ variant }), className)} {...props}>
      <span aria-hidden="true" className="size-1.5 rounded-full bg-current" />
      <span>{children}</span>
    </span>
  );
}
