import { useCallback, useEffect, useState } from 'react';
import type { ReactNode } from 'react';
import { Navigate, Route, Routes } from 'react-router';

import { areas } from './areas/registry';
import { ErrorNotice } from './components/ErrorNotice';
import { Shell } from './components/Shell';
import { fetchSession, sessionEvents, toApiError } from './lib/api';
import type { LoadOptions } from './lib/api';
import type { Session } from './lib/schemas';
import { applyTheme } from './lib/theme';
import { useResource } from './lib/useResource';
import { MorePage } from './pages/MorePage';
import { NotFoundPage } from './pages/NotFoundPage';
import { SignInPage } from './pages/SignInPage';

type Access =
  | { status: 'signed_in'; session: Session }
  | { status: 'signed_out'; isSessionOver: boolean };

const signedOut: Access = { status: 'signed_out', isSessionOver: false };

async function findAccess(options: LoadOptions): Promise<Access> {
  try {
    return { status: 'signed_in', session: await fetchSession(options) };
  } catch (reason) {
    const error = toApiError(reason);
    if (error.isSessionOver) {
      return signedOut;
    }
    throw error;
  }
}

const SIGNED_IN_KEY = 'homepanel-signed-in';

/** Only decides what to show while the server is asked. */
function wasSignedIn(): boolean {
  return localStorage.getItem(SIGNED_IN_KEY) === 'true';
}

function rememberSignedIn(isSignedIn: boolean): void {
  localStorage.setItem(SIGNED_IN_KEY, String(isSignedIn));
}

const GRAPHICS_CARD_KEY = 'homepanel-graphics-card';

/** Keeps the navigation from moving when the server has answered. */
function hadGraphicsCard(): boolean {
  return localStorage.getItem(GRAPHICS_CARD_KEY) === 'true';
}

export function App(): ReactNode {
  const start = useResource(findAccess);
  const [laterAccess, setLaterAccess] = useState<Access | null>(null);
  const access = laterAccess ?? start.data;

  useEffect(() => {
    const onSessionOver = (): void => {
      if (access?.status === 'signed_in') {
        setLaterAccess({ status: 'signed_out', isSessionOver: true });
      }
    };
    const onSignedOut = (): void => {
      setLaterAccess(signedOut);
    };
    sessionEvents.addEventListener('sessionover', onSessionOver);
    sessionEvents.addEventListener('signedout', onSignedOut);

    return () => {
      sessionEvents.removeEventListener('sessionover', onSessionOver);
      sessionEvents.removeEventListener('signedout', onSignedOut);
    };
  }, [access]);

  useEffect(() => {
    if (access === null) {
      return;
    }
    rememberSignedIn(access.status === 'signed_in');
    if (access.status === 'signed_in') {
      applyTheme(access.session.theme);
      localStorage.setItem(GRAPHICS_CARD_KEY, String(access.session.has_graphics_card));
    }
  }, [access]);

  const onSignedIn = useCallback((session: Session) => {
    setLaterAccess({ status: 'signed_in', session });
  }, []);

  if (access === null) {
    return (
      <>
        {start.error === null && wasSignedIn() && (
          <Shell session={null} hasGraphicsCard={hadGraphicsCard()} />
        )}
        {start.error === null && (
          <p role="status" className="visually-hidden">
            Loading
          </p>
        )}
        {start.error !== null && (
          <main className="p-4">
            <ErrorNotice error={start.error} onRetry={start.reload} />
          </main>
        )}
      </>
    );
  }
  if (access.status === 'signed_out') {
    return <SignInPage isSessionOver={access.isSessionOver} onSignedIn={onSignedIn} />;
  }

  const { session } = access;
  const hasGraphicsCard = session.has_graphics_card;

  return (
    <Routes>
      <Route element={<Shell session={session} hasGraphicsCard={hasGraphicsCard} />}>
        <Route index element={<Navigate to={`/${areas[0]?.path ?? 'settings'}`} replace />} />
        {areas.map(({ path, Page }) => (
          <Route key={path} path={`${path}/*`} element={<Page />} />
        ))}
        <Route path="more" element={<MorePage hasGraphicsCard={hasGraphicsCard} />} />
        <Route path="*" element={<NotFoundPage />} />
      </Route>
    </Routes>
  );
}
