import type { ReactNode } from 'react';

import type { ApiError } from '../lib/api';

interface ErrorNoticeProps {
  error: ApiError;
  onRetry?: () => void;
}

export function ErrorNotice({ error, onRetry }: ErrorNoticeProps): ReactNode {
  return (
    <div className="notice" role="alert">
      <div className="notice-text">
        {error.isDisconnected && <strong>Disconnected</strong>}
        <p>{error.message}</p>
        {error.isDisconnected && onRetry !== undefined && <p>Trying again every 5 seconds.</p>}
        {error.detail !== null && <pre>{error.detail}</pre>}
      </div>
      {onRetry !== undefined && (
        <button type="button" onClick={onRetry}>
          Try again
        </button>
      )}
    </div>
  );
}
