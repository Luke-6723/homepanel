import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router';

import { ErrorNotice } from '../../components/ErrorNotice';
import { PageTitle } from '../../components/PageTitle';
import { ApiError, toApiError } from '../../lib/api';
import { finishDiscordSignIn } from './api';

function readAnswer(answer: URLSearchParams): { code: string; state: string } | null {
  const code = answer.get('code');
  const state = answer.get('state');
  if (code === null || state === null) {
    return null;
  }

  return { code, state };
}

/** Discord sends the browser here after the user allowed or refused the app. */
export function DiscordReturn(): ReactNode {
  const [parameters] = useSearchParams();
  const navigate = useNavigate();
  const isFinishing = useRef(false);
  const [failure, setFailure] = useState<ApiError | null>(null);
  const answer = readAnswer(parameters);
  let error = failure;
  if (answer === null) {
    const reason = parameters.get('error_description');
    error = new ApiError('refused', 'Discord did not connect the app.', reason);
  }

  useEffect(() => {
    // The code works only once.
    if (answer === null || isFinishing.current) {
      return;
    }
    isFinishing.current = true;

    finishDiscordSignIn(answer.code, answer.state).then(
      () => navigate('/alerts', { replace: true }),
      (reason: unknown) => {
        setFailure(toApiError(reason));
      },
    );
  }, [answer, navigate]);

  return (
    <>
      <PageTitle area="Alerts">Connecting to Discord</PageTitle>
      {error === null && <p role="status">Working</p>}
      {error !== null && (
        <>
          <ErrorNotice error={error} />
          <Link className="standalone-link" to="/alerts" replace>
            Back to Alerts
          </Link>
        </>
      )}
    </>
  );
}
