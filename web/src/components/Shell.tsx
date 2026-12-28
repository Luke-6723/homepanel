import { LogOut, Menu } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Link, NavLink, Outlet, useLocation } from 'react-router';

import type { Area } from '../areas/area';
import { areaGroups, areas, availableAreas, moreAreas, phoneAreas } from '../areas/registry';
import { signOut, toApiError } from '../lib/api';
import type { ApiError } from '../lib/api';
import type { Hardware } from '../lib/hardware';
import type { Session } from '../lib/schemas';
import { ErrorNotice } from './ErrorNotice';
import { Button } from './ui/button';

const bottomBarSize = 5;

const barLinkClasses =
  'relative flex min-h-15 flex-col items-center justify-center gap-1 text-xs font-medium text-muted-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset aria-[current=page]:text-link [&>svg]:size-5';

interface AreaLinkProps {
  area: Area;
  /** Counts need a session. */
  hasBadge: boolean;
}

function SidebarLink({ area, hasBadge }: AreaLinkProps): ReactNode {
  const { path, name, Icon, Badge } = area;

  return (
    <NavLink
      to={`/${path}`}
      data-slot="sidebar-link"
      className="flex h-9 items-center gap-3 rounded-lg px-2.5 text-sm font-medium text-muted-foreground outline-none transition-colors hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-[current=page]:bg-primary/20 aria-[current=page]:text-foreground aria-[current=page]:[&>svg]:text-link"
    >
      <Icon className="size-4 shrink-0" />
      <span className="flex flex-1 items-center justify-between">
        {name}
        {hasBadge && Badge !== undefined && <Badge />}
      </span>
    </NavLink>
  );
}

interface BottomBarProps {
  currentPath: string;
  hasBadges: boolean;
}

function BottomBar({ currentPath, hasBadges }: BottomBarProps): ReactNode {
  const isUnderMore = moreAreas.some((area) => area.path === currentPath);
  const needsMore = areas.length > bottomBarSize;
  let shown = phoneAreas;
  if (!needsMore) {
    shown = areas;
  }

  return (
    <nav
      aria-label="Main"
      className="sticky bottom-0 z-10 grid auto-cols-fr grid-flow-col border-t bg-sidebar pb-[env(safe-area-inset-bottom)] min-[761px]:hidden"
    >
      {shown.map(({ path, name, Icon, Badge }) => (
        <NavLink key={path} to={`/${path}`} data-slot="bar-link" className={barLinkClasses}>
          <Icon />
          <span>{name}</span>
          {hasBadges && Badge !== undefined && (
            <span className="absolute top-1 left-1/2 ml-1.5">
              <Badge />
            </span>
          )}
        </NavLink>
      ))}
      {needsMore && (
        <Link
          to="/more"
          data-slot="bar-link"
          className={barLinkClasses}
          {...((isUnderMore || currentPath === 'more') && { 'aria-current': 'page' })}
        >
          <Menu />
          More
        </Link>
      )}
    </nav>
  );
}

interface ShellProps {
  /** Null while the panel finds out who is signed in. */
  session: Session | null;
  hardware: Hardware;
}

/** The frame around every page. */
export function Shell({ session, hardware }: ShellProps): ReactNode {
  const { pathname } = useLocation();
  const shownPath = useRef(pathname);
  const content = useRef<HTMLElement>(null);
  const [error, setError] = useState<ApiError | null>(null);

  useEffect(() => {
    if (shownPath.current === pathname) {
      return;
    }
    shownPath.current = pathname;
    window.scrollTo(0, 0);
    content.current?.focus({ preventScroll: true });
  }, [pathname]);

  const leave = (): void => {
    signOut().catch((reason: unknown) => {
      setError(toApiError(reason));
    });
  };

  return (
    <div className="grid min-h-screen grid-cols-[248px_minmax(0,1fr)] max-[760px]:flex max-[760px]:flex-col">
      <a className="skip-link" href="#content">
        Skip to content
      </a>
      <header className="sticky top-0 flex h-screen flex-col gap-5 overflow-y-auto border-r bg-sidebar p-3 max-[760px]:static max-[760px]:h-auto max-[760px]:flex-row max-[760px]:items-center max-[760px]:justify-between max-[760px]:border-r-0 max-[760px]:border-b max-[760px]:px-4">
        <div className="flex items-center gap-3 px-2.5 pt-2 max-[760px]:p-0">
          <img src="/icon.svg" alt="" className="size-8 rounded-lg" />
          <div className="leading-tight wrap-anywhere">
            <p className="text-[15px] font-semibold">homepanel</p>
            <p className="text-xs text-muted-foreground">{session?.server_name ?? '\u00a0'}</p>
          </div>
        </div>
        <nav className="flex flex-col gap-5 max-[760px]:hidden" aria-label="Main">
          {areaGroups.map((group) => (
            <div key={group.name} className="flex flex-col gap-0.5">
              <p className="px-2.5 pb-1 text-xs font-medium text-muted-foreground">{group.name}</p>
              {availableAreas(group.areas, hardware).map((area) => (
                <SidebarLink key={area.path} area={area} hasBadge={session !== null} />
              ))}
            </div>
          ))}
        </nav>
        <div className="mt-auto flex items-center justify-between gap-2 border-t px-2.5 pt-3 max-[760px]:m-0 max-[760px]:border-0 max-[760px]:p-0">
          <div className="text-sm leading-tight wrap-anywhere max-[760px]:hidden">
            <p className="font-medium">{session?.username ?? '\u00a0'}</p>
            <p className="text-xs text-muted-foreground">homepanel {session?.version}</p>
          </div>
          <Button variant="ghost" size="sm" onClick={leave}>
            <LogOut />
            Sign out
          </Button>
        </div>
      </header>
      <main
        id="content"
        ref={content}
        tabIndex={-1}
        className="flex w-full max-w-[1280px] flex-col gap-6 px-8 pt-7 pb-10 max-[760px]:flex-1 max-[760px]:px-4 max-[760px]:pt-5"
      >
        {error !== null && <ErrorNotice error={error} />}
        <Outlet />
      </main>
      <BottomBar currentPath={pathname.split('/')[1] ?? ''} hasBadges={session !== null} />
    </div>
  );
}
