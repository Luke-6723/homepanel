import { useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { ResourceView } from '../../components/ResourceView';
import { Section } from '../../components/Section';
import { Time } from '../../components/Time';
import { Badge } from '../../components/ui/badge';
import { Button } from '../../components/ui/button';
import { CardPanel } from '../../components/ui/card';
import { Table, TableCell, TableHead, TableRow, TableRowHead } from '../../components/ui/table';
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
    <TableRow>
      <TableRowHead>
        {session.username}
        <span className="block font-normal text-muted-foreground">From {session.client_address}</span>
        {session.is_current && <Badge>This session</Badge>}
      </TableRowHead>
      <TableCell>
        <Time at={session.last_used_at} />
      </TableCell>
      <TableCell className="text-right">
        {session.is_current && (
          <Button size="sm" onClick={end}>
            Sign out
          </Button>
        )}
        {!session.is_current && (
          <Button
            size="sm"
            aria-label={`End the session of ${session.username} from ${session.client_address}`}
            onClick={end}
          >
            End
          </Button>
        )}
      </TableCell>
    </TableRow>
  );
}

export function ActiveSessions(): ReactNode {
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
      signOut().catch(showError);
      return;
    }

    endSession(session.id).then(() => {
      setMessage(`The session from ${session.client_address} has ended.`);
      heading.current?.focus();
      sessions.reload();
    }, showError);
  };

  return (
    <Section title="Active sessions" headingRef={heading} status={message}>
      {error !== null && (
        <CardPanel>
          <ErrorNotice error={error} />
        </CardPanel>
      )}
      <ResourceView resource={sessions} name="sessions">
        {(loaded) => (
          <Table>
            <thead>
              <tr>
                <TableHead>User</TableHead>
                <TableHead>Last used</TableHead>
                <TableHead>
                  <span className="visually-hidden">Actions</span>
                </TableHead>
              </tr>
            </thead>
            <tbody>
              {loaded.map((session) => (
                <SessionRow key={session.id} session={session} onEnd={end} />
              ))}
            </tbody>
          </Table>
        )}
      </ResourceView>
    </Section>
  );
}
