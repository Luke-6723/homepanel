import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Link, NavLink, Outlet, useLocation } from 'react-router';

import type { Area } from '../areas/area';
import { areas, moreAreas, phoneAreas } from '../areas/registry';
import { signOut, toApiError } from '../lib/api';
import type { ApiError } from '../lib/api';
import type { Session } from '../lib/schemas';
import { ErrorNotice } from './ErrorNotice';

const bottomBarSize = 5;

function NavigationLink({ area }: { area: Area }): ReactNode {
  const { path, name, Badge } = area;

  return (
    <NavLink to={`/${path}`}>
      {name}
      {Badge !== undefined && <Badge />}
    </NavLink>
  );
}

function BottomBar({ currentPath }: { currentPath: string }): ReactNode {
  const isUnderMore = moreAreas.some((area) => area.path === currentPath);
  const needsMore = areas.length > bottomBarSize;
  let shown = phoneAreas;
  if (!needsMore) {
    shown = areas;
  }

  return (
    <nav className="bottom-bar" aria-label="Main">
      {shown.map((area) => (
        <NavigationLink key={area.path} area={area} />
      ))}
      {needsMore && (
        <Link
          to="/more"
          {...((isUnderMore || currentPath === 'more') && { 'aria-current': 'page' })}
        >
          More
        </Link>
      )}
    </nav>
  );
}

export function Shell({ session }: { session: Session }): ReactNode {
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
    <div className="shell">
      <a className="skip-link" href="#content">
        Skip to content
      </a>
      <header className="sidebar">
        <div className="brand">
          homepanel
          <span>{session.server_name}</span>
        </div>
        <nav className="sidebar-links" aria-label="Main">
          {areas.map((area) => (
            <NavigationLink key={area.path} area={area} />
          ))}
        </nav>
        <div className="account">
          <p>
            {session.username}
            <span>homepanel {session.version}</span>
          </p>
          <button type="button" onClick={leave}>
            Sign out
          </button>
        </div>
      </header>
      <main id="content" ref={content} tabIndex={-1}>
        {error !== null && <ErrorNotice error={error} />}
        <Outlet />
      </main>
      <BottomBar currentPath={pathname.split('/')[1] ?? ''} />
    </div>
  );
}
