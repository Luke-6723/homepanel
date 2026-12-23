import { useRef, useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../components/ErrorNotice';
import { signIn, toApiError } from '../lib/api';
import type { ApiError } from '../lib/api';
import type { Session } from '../lib/schemas';

interface SignInPageProps {
  isSessionOver: boolean;
  onSignedIn: (session: Session) => void;
}

export function SignInPage({ isSessionOver, onSignedIn }: SignInPageProps): ReactNode {
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [error, setError] = useState<ApiError | null>(null);
  const [isBusy, setIsBusy] = useState(false);
  const passwordField = useRef<HTMLInputElement>(null);

  const submit = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    if (isBusy) {
      return;
    }
    setIsBusy(true);
    setError(null);

    signIn(username, password).then(onSignedIn, (reason: unknown) => {
      setError(toApiError(reason));
      setIsBusy(false);
      setPassword('');
      passwordField.current?.focus();
    });
  };

  return (
    <main className="sign-in">
      <title>Sign in - homepanel</title>
      <form className="panel" onSubmit={submit}>
        <h1>Sign in to homepanel</h1>
        {isSessionOver && error === null && (
          <p role="status">Your session has ended. Sign in again to continue.</p>
        )}
        <p className="secondary">
          Use your Linux account on this server. It must be in the sudo group.
        </p>
        {error !== null && <ErrorNotice error={error} />}
        <label>
          Username
          <input
            name="username"
            autoComplete="username"
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            required
            value={username}
            onChange={(event) => {
              setUsername(event.target.value);
            }}
          />
        </label>
        <label>
          Password
          <input
            ref={passwordField}
            name="password"
            type="password"
            autoComplete="current-password"
            required
            value={password}
            onChange={(event) => {
              setPassword(event.target.value);
            }}
          />
        </label>
        <button type="submit" className="primary" aria-disabled={isBusy}>
          {isBusy && 'Signing in'}
          {!isBusy && 'Sign in'}
        </button>
      </form>
    </main>
  );
}
