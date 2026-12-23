import type { Resource } from '../../lib/useResource';

/** One lost connection stops every part of the page, so it is reported only once. */
export function withoutRepeatedError<T>(resource: Resource<T>, isReported: boolean): Resource<T> {
  if (isReported && resource.error?.isDisconnected === true) {
    return { ...resource, error: null };
  }

  return resource;
}
