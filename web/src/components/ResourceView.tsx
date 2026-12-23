import type { ReactNode } from 'react';

import type { Resource } from '../lib/useResource';
import { ErrorNotice } from './ErrorNotice';

interface ResourceViewProps<T> {
  resource: Resource<T>;
  children: (data: T) => ReactNode;
}

/** Shows data with its loading, error and disconnected states. Old data stays visible. */
export function ResourceView<T>({ resource, children }: ResourceViewProps<T>): ReactNode {
  const { data, error, reload } = resource;
  const isLoading = data === null && error === null;

  return (
    <>
      {isLoading && (
        <p role="status" className="text-sm text-muted-foreground">
          Loading
        </p>
      )}
      {error !== null && <ErrorNotice error={error} onRetry={reload} />}
      {data !== null && children(data)}
    </>
  );
}
