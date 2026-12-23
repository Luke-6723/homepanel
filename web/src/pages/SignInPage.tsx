import { useRef, useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../components/ErrorNotice';
import { Button } from '../components/ui/button';
import { Card } from '../components/ui/card';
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
    <main className="grid min-h-screen place-content-center grid-cols-[minmax(0,380px)] p-4">
      <title>Sign in - homepanel</title>
      <Card>
        <form className="flex flex-col gap-4 p-6" onSubmit={submit}>
          <div className="flex flex-col items-center gap-3 text-center">
            <img src="/icon.svg" alt="" className="size-11 rounded-xl" />
            <h1 className="text-xl font-semibold tracking-tight">Sign in to homepanel</h1>
          </div>
          {isSessionOver && error === null && (
            <p role="status">Your session has ended. Sign in again to continue.</p>
          )}
          <p className="-mt-2 text-center text-sm text-muted-foreground">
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
          <Button type="submit" variant="default" aria-disabled={isBusy}>
            {isBusy && 'Signing in'}
            {!isBusy && 'Sign in'}
          </Button>
        </form>
      </Card>
    </main>
  );
}
