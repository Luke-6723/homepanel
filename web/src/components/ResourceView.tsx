import type { ReactNode } from 'react';

import { useRememberedHeight } from '../lib/rememberedHeight';
import { isLoading } from '../lib/useResource';
import type { Resource } from '../lib/useResource';
import { ErrorNotice } from './ErrorNotice';
import { RowsSkeleton } from './Skeleton';

interface PartProps {
  /** Tells the parts of one page apart. */
  name: string;
  children: ReactNode;
}

/** Shown while a part loads. It is as high as that part was the last time. */
function Placeholder({ name, children }: PartProps): ReactNode {
  const { height } = useRememberedHeight(name);

  return (
    <>
      <p role="status" className="visually-hidden">
        Loading
      </p>
      <div
        inert
        className="loading group/loading flex flex-col gap-[inherit] *:shrink-0 *:last:shrink *:last:grow data-remembered:overflow-hidden"
        {...(height !== null && { 'data-remembered': true, style: { height } })}
      >
        {children}
      </div>
    </>
  );
}

/** Remembers its height for the placeholder of the same name. */
export function Measured({ name, children }: PartProps): ReactNode {
  const { measure } = useRememberedHeight(name);

  return (
    <div ref={measure} className="flex flex-col gap-[inherit]">
      {children}
    </div>
  );
}

interface ResourceViewProps<T> {
  resource: Resource<T>;
  /** Tells the parts of one page apart, to remember how high each one is. */
  name: string;
  /** Grey shapes in the place of the data. */
  skeleton?: ReactNode;
  children: (data: T) => ReactNode;
}

/** Shows data with its loading, error and disconnected states. Old data stays visible. */
export function ResourceView<T>(props: ResourceViewProps<T>): ReactNode {
  const { resource, name, skeleton = <RowsSkeleton />, children } = props;
  const { data, error, reload } = resource;

  return (
    <>
      {isLoading(resource) && <Placeholder name={name}>{skeleton}</Placeholder>}
      {error !== null && <ErrorNotice error={error} onRetry={reload} />}
      {data !== null && <Measured name={name}>{children(data)}</Measured>}
    </>
  );
}
