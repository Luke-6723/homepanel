// Adapted from coss ui, see LICENSE in this folder.
import { mergeProps } from '@base-ui/react/merge-props';
import { useRender } from '@base-ui/react/use-render';
import { cva } from 'class-variance-authority';
import type { VariantProps } from 'class-variance-authority';
import type { ReactElement } from 'react';

import { cn } from './cn';

const buttonVariants = cva(
  "relative inline-flex shrink-0 cursor-pointer items-center justify-center gap-2 whitespace-nowrap rounded-lg border text-sm font-medium outline-none transition-[background-color,box-shadow] before:pointer-events-none before:absolute before:inset-0 before:rounded-[calc(var(--radius-lg)-1px)] pointer-coarse:after:absolute pointer-coarse:after:size-full pointer-coarse:after:min-h-11 pointer-coarse:after:min-w-11 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background aria-disabled:cursor-not-allowed aria-disabled:opacity-60 [&_svg]:pointer-events-none [&_svg]:-mx-0.5 [&_svg]:size-4 [&_svg]:shrink-0 [&_svg]:opacity-80",
  {
    defaultVariants: { size: 'default', variant: 'outline' },
    variants: {
      size: {
        default: 'h-9 px-3',
        icon: 'size-8',
        sm: 'h-8 gap-1.5 px-2.5',
      },
      variant: {
        default:
          'border-primary bg-primary text-primary-foreground inset-shadow-[0_1px_--theme(--color-white/16%)] shadow-primary/24 shadow-xs hover:bg-primary/90',
        destructive:
          'border-destructive bg-destructive text-white inset-shadow-[0_1px_--theme(--color-white/16%)] shadow-destructive/24 shadow-xs hover:bg-destructive/90',
        ghost: 'border-transparent text-foreground hover:bg-accent data-popup-open:bg-accent',
        outline:
          'border-input bg-popover text-foreground shadow-xs/5 before:shadow-[0_1px_--theme(--color-black/4%)] hover:bg-(--control-hover) dark:before:shadow-[0_-1px_--theme(--color-white/6%)]',
      },
    },
  },
);

type ButtonProps = useRender.ComponentProps<'button'> & VariantProps<typeof buttonVariants>;

/** Pass `render={<Link to="..." />}` for a link that looks like a button. */
export function Button(props: ButtonProps): ReactElement {
  const { className, variant, size, render, ...rest } = props;
  const base: Record<string, string> = {
    className: cn(buttonVariants({ size, variant }), className),
    'data-slot': 'button',
  };
  if (render === undefined) {
    base.type = 'button';
  }

  return useRender({
    defaultTagName: 'button',
    props: mergeProps<'button'>(base, rest),
    render,
  });
}
