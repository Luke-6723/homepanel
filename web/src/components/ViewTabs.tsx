import type { ReactNode } from 'react';
import { NavLink } from 'react-router';

interface ViewTabsProps {
  /** Names the area whose views these are. */
  label: string;
  views: { to: string; name: string; count?: number | undefined }[];
}

/** The views of one area. Each has its own address. The first one is the area's own page. */
export function ViewTabs({ label, views }: ViewTabsProps): ReactNode {
  return (
    <nav
      aria-label={label}
      className="flex w-fit max-w-full gap-0.5 overflow-x-auto rounded-xl border bg-muted p-1"
    >
      {views.map(({ to, name, count }, index) => (
        <NavLink
          key={to}
          to={to}
          end={index === 0}
          data-slot="view-tab"
          className="inline-flex h-8 shrink-0 items-center gap-2 rounded-lg px-3 text-sm font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-[current=page]:bg-(--tab) aria-[current=page]:text-foreground aria-[current=page]:shadow-sm max-sm:h-10"
        >
          {name}{' '}
          {count !== undefined && (
            <span className="text-xs text-muted-foreground tabular-nums">{count}</span>
          )}
        </NavLink>
      ))}
    </nav>
  );
}
