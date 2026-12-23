import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { NavLink, Outlet, useLocation } from 'react-router';

import { signOut, toApiError } from '../lib/api';
import type { ApiError } from '../lib/api';
import type { Session } from '../lib/schemas';
import { ErrorNotice } from './ErrorNotice';

const areas = [
  { path: '/activity', name: 'Activity' },
  { path: '/settings', name: 'Settings' },
];

interface ShellProps {
  session: Session;
  onSignedOut: () => void;
}

function AreaLinks(): ReactNode {
  return areas.map((area) => (
    <NavLink key={area.path} to={area.path}>
      {area.name}
    </NavLink>
  ));
}

export function Shell({ session, onSignedOut }: ShellProps): ReactNode {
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
    signOut().then(onSignedOut, (reason: unknown) => {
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
          <AreaLinks />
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
      <nav className="bottom-bar" aria-label="Main">
        <AreaLinks />
      </nav>
    </div>
  );
}
