import { useCallback, useEffect, useState } from 'react';
import type { ReactNode } from 'react';
import { Navigate, Route, Routes } from 'react-router';

import { ErrorNotice } from './components/ErrorNotice';
import { Shell } from './components/Shell';
import { fetchSession, sessionEvents, toApiError } from './lib/api';
import type { Session } from './lib/schemas';
import { applyTheme } from './lib/theme';
import { useResource } from './lib/useResource';
import { ActivityPage } from './pages/ActivityPage';
import { NotFoundPage } from './pages/NotFoundPage';
import { SettingsPage } from './pages/SettingsPage';
import { SignInPage } from './pages/SignInPage';

type Access =
  | { status: 'signed_in'; session: Session }
  | { status: 'signed_out'; isSessionOver: boolean };

const signedOut: Access = { status: 'signed_out', isSessionOver: false };

async function findAccess(): Promise<Access> {
  try {
    return { status: 'signed_in', session: await fetchSession() };
  } catch (reason) {
    const error = toApiError(reason);
    if (error.isSessionOver) {
      return signedOut;
    }
    throw error;
  }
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
    sessionEvents.addEventListener('sessionover', onSessionOver);

    return () => {
      sessionEvents.removeEventListener('sessionover', onSessionOver);
    };
  }, [access]);

  useEffect(() => {
    if (access?.status === 'signed_in') {
      applyTheme(access.session.theme);
    }
  }, [access]);

  const onSignedIn = useCallback((session: Session) => {
    setLaterAccess({ status: 'signed_in', session });
  }, []);
  const onSignedOut = useCallback(() => {
    setLaterAccess(signedOut);
  }, []);

  if (access === null) {
    return (
      <main className="sign-in">
        {start.error === null && <p role="status">Loading</p>}
        {start.error !== null && <ErrorNotice error={start.error} onRetry={start.reload} />}
      </main>
    );
  }
  if (access.status === 'signed_out') {
    return <SignInPage isSessionOver={access.isSessionOver} onSignedIn={onSignedIn} />;
  }

  return (
    <Routes>
      <Route element={<Shell session={access.session} onSignedOut={onSignedOut} />}>
        <Route index element={<Navigate to="/activity" replace />} />
        <Route path="activity" element={<ActivityPage />} />
        <Route path="settings" element={<SettingsPage onSignedOut={onSignedOut} />} />
        <Route path="*" element={<NotFoundPage />} />
      </Route>
    </Routes>
  );
}
