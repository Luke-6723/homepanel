import { useEffect, useState } from 'react';
import type { ReactNode } from 'react';
import { Link, useParams } from 'react-router';

import { ErrorNotice } from '../../components/ErrorNotice';
import { PageTitle } from '../../components/PageTitle';
import { ApiError, fetchSession } from '../../lib/api';
import { streamUrl } from '../../lib/useLive';
import { logsPath, readLogMessage } from './api';
import { OutputBox } from './OutputBox';

const MAX_LINES = 2000;

function FollowedLog({ container, onAgain }: { container: string; onAgain: () => void }): ReactNode {
  const [lines, setLines] = useState<string[]>([]);
  const [error, setError] = useState<ApiError | null>(null);
  const [hasEnded, setHasEnded] = useState(false);

  useEffect(() => {
    const socket = new WebSocket(streamUrl(logsPath(container)));

    socket.onmessage = (event: MessageEvent<unknown>) => {
      const message = readLogMessage(event.data);
      if (message.type === 'failed') {
        setError(new ApiError('tool_failed', 'Docker cannot show this log.', message.value));
        return;
      }
      setLines((current) => [...current, ...message.value].slice(-MAX_LINES));
    };
    socket.onclose = () => {
      setHasEnded(true);
      // A WebSocket does not say why it was refused. This finds out if the session ended.
      fetchSession({ isBackground: true }).catch(() => undefined);
    };

    return () => {
      socket.onclose = null;
      socket.close();
    };
  }, [container]);

  return (
    <>
      {error !== null && <ErrorNotice error={error} />}
      <div className="row">
        <p role="status">
          {hasEnded && 'The log has ended, because the container stopped or the connection was lost.'}
          {!hasEnded && lines.length === 0 && 'Nothing in the log yet. New lines appear here.'}
          {!hasEnded && lines.length > 0 && 'Following. New lines appear at the end.'}
        </p>
        {hasEnded && (
          <button type="button" onClick={onAgain}>
            Follow again
          </button>
        )}
      </div>
      {lines.length > 0 && <OutputBox label={`Log of ${container}`} text={lines.join('\n')} />}
    </>
  );
}

export function LogPage(): ReactNode {
  const { name = '' } = useParams();
  const [attempt, setAttempt] = useState(0);

  return (
    <>
      <PageTitle area="Docker">Log of {name}</PageTitle>
      <Link className="standalone-link" to="/docker">
        Back to Docker
      </Link>
      <FollowedLog
        key={`${name} ${String(attempt)}`}
        container={name}
        onAgain={() => {
          setAttempt((current) => current + 1);
        }}
      />
    </>
  );
}
