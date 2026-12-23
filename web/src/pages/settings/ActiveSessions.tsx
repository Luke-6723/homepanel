import { useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { ResourceView } from '../../components/ResourceView';
import { Time } from '../../components/Time';
import { endSession, fetchActiveSessions, signOut, toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';
import type { ActiveSession } from '../../lib/schemas';
import { useResource } from '../../lib/useResource';

interface SessionRowProps {
  session: ActiveSession;
  onEnd: (session: ActiveSession) => void;
}

function SessionRow({ session, onEnd }: SessionRowProps): ReactNode {
  const end = (): void => {
    onEnd(session);
  };

  return (
    <tr>
      <th scope="row">
        {session.username}
        <span className="secondary line">From {session.client_address}</span>
        {session.is_current && <span className="tag">This session</span>}
      </th>
      <td>
        <Time at={session.last_used_at} />
      </td>
      <td className="action">
        {session.is_current && (
          <button type="button" onClick={end}>
            Sign out
          </button>
        )}
        {!session.is_current && (
          <button
            type="button"
            aria-label={`End the session of ${session.username} from ${session.client_address}`}
            onClick={end}
          >
            End
          </button>
        )}
      </td>
    </tr>
  );
}

export function ActiveSessions({ onSignedOut }: { onSignedOut: () => void }): ReactNode {
  const sessions = useResource(fetchActiveSessions);
  const [error, setError] = useState<ApiError | null>(null);
  const [message, setMessage] = useState('');
  const heading = useRef<HTMLHeadingElement>(null);

  const showError = (reason: unknown): void => {
    setError(toApiError(reason));
    sessions.reload();
  };

  const end = (session: ActiveSession): void => {
    setError(null);
    setMessage('');
    if (session.is_current) {
      signOut().then(onSignedOut, showError);
      return;
    }

    endSession(session.id).then(() => {
      setMessage(`The session from ${session.client_address} has ended.`);
      heading.current?.focus();
      sessions.reload();
    }, showError);
  };

  return (
    <section>
      <h2 ref={heading} tabIndex={-1}>
        Active sessions
      </h2>
      <p role="status">{message}</p>
      {error !== null && <ErrorNotice error={error} />}
      <ResourceView resource={sessions}>
        {(loaded) => (
          <table>
            <thead>
              <tr>
                <th scope="col">User</th>
                <th scope="col">Last used</th>
                <th scope="col">Action</th>
              </tr>
            </thead>
            <tbody>
              {loaded.map((session) => (
                <SessionRow key={session.id} session={session} onEnd={end} />
              ))}
            </tbody>
          </table>
        )}
      </ResourceView>
    </section>
  );
}
