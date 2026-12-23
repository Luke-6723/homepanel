import { CircleAlert } from 'lucide-react';
import type { ReactNode } from 'react';

import type { ApiError } from '../lib/api';
import { Button } from './ui/button';

interface ErrorNoticeProps {
  error: ApiError;
  onRetry?: () => void;
}

export function ErrorNotice({ error, onRetry }: ErrorNoticeProps): ReactNode {
  return (
    <div
      role="alert"
      className="flex flex-wrap items-start gap-3 rounded-xl border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm"
    >
      <CircleAlert className="mt-0.5 size-4 shrink-0 text-destructive-foreground" />
      <div className="flex-[1_1_200px]">
        {error.isDisconnected && <strong className="font-semibold">Disconnected</strong>}
        <p>{error.message}</p>
        {error.isDisconnected && onRetry !== undefined && <p>Trying again every 5 seconds.</p>}
        {error.detail !== null && <pre className="mt-2">{error.detail}</pre>}
      </div>
      {onRetry !== undefined && (
        <Button size="sm" onClick={onRetry}>
          Try again
        </Button>
      )}
    </div>
  );
}
