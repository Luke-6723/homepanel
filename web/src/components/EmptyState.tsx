import type { LucideIcon } from 'lucide-react';
import type { ReactNode } from 'react';

interface EmptyStateProps {
  Icon: LucideIcon;
  /** Says what is not there, and what would make it appear. */
  children: ReactNode;
}

export function EmptyState({ Icon, children }: EmptyStateProps): ReactNode {
  return (
    <div className="flex flex-col items-center gap-3 border-t px-5 py-9 text-center text-sm text-muted-foreground first:border-t-0">
      <span className="grid size-10 place-content-center rounded-xl border bg-muted">
        <Icon className="size-5" />
      </span>
      <p className="max-w-md">{children}</p>
    </div>
  );
}
