import { useCallback, useEffect, useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { Time } from '../../components/Time';
import { fetchAudit, toApiError } from '../../lib/api';
import type { ApiError, LoadOptions } from '../../lib/api';
import { countOf, describeEntry } from '../../lib/format';
import type { AuditEntry, AuditPage } from '../../lib/schemas';
import { useResource } from '../../lib/useResource';

function titleFor(page: AuditPage | null): string {
  if (page === null) {
    return 'Activity';
  }
  if (page.failures_last_day === 0) {
    return 'Nothing failed in the last 24 hours';
  }

  const failures = countOf(page.failures_last_day, 'action', 'actions');
  return `${failures} failed in the last 24 hours`;
}

function ResultTag({ result }: { result: AuditEntry['result'] }): ReactNode {
  if (result === 'failed') {
    return <span className="tag failed">Failed</span>;
  }

  return <span className="tag">Done</span>;
}

function rowId(entryId: number): string {
  return `entry-${String(entryId)}`;
}

function EntryRow({ entry }: { entry: AuditEntry }): ReactNode {
  return (
    <tr id={rowId(entry.id)} tabIndex={-1}>
      <td className="when">
        <Time at={entry.at} />
      </td>
      <td>
        {describeEntry(entry)}
        {entry.detail !== '' && <span className="secondary line">{entry.detail}</span>}
        <span className="secondary line">From {entry.client_address}</span>
      </td>
      <td>
        <ResultTag result={entry.result} />
      </td>
    </tr>
  );
}

function EntryList({ firstPage }: { firstPage: AuditPage }): ReactNode {
  const [olderPages, setOlderPages] = useState<AuditPage[]>([]);
  const [error, setError] = useState<ApiError | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const pages = [firstPage, ...olderPages];
  const entries = pages.flatMap((page) => page.entries);
  const hasMore = pages.at(-1)?.has_more === true;

  const firstOlderId = olderPages.at(-1)?.entries[0]?.id;

  useEffect(() => {
    if (firstOlderId !== undefined) {
      document.getElementById(rowId(firstOlderId))?.focus();
    }
  }, [firstOlderId]);

  const loadOlder = (): void => {
    if (isLoading) {
      return;
    }
    setIsLoading(true);
    setError(null);

    fetchAudit(entries.at(-1)?.id)
      .then(
        (page) => {
          setOlderPages((current) => [...current, page]);
        },
        (reason: unknown) => {
          setError(toApiError(reason));
        },
      )
      .finally(() => {
        setIsLoading(false);
      });
  };

  if (entries.length === 0) {
    return <p>Nothing has happened yet. Sign-ins and changes will be listed here.</p>;
  }

  return (
    <>
      <table>
        <caption className="visually-hidden">Sign-ins and changes, newest first</caption>
        <thead>
          <tr>
            <th scope="col">When</th>
            <th scope="col">What</th>
            <th scope="col">Result</th>
          </tr>
        </thead>
        <tbody>
          {entries.map((entry) => (
            <EntryRow key={entry.id} entry={entry} />
          ))}
        </tbody>
      </table>
      {error !== null && <ErrorNotice error={error} />}
      {hasMore && (
        <button type="button" className="fit" aria-disabled={isLoading} onClick={loadOlder}>
          {isLoading && 'Loading'}
          {!isLoading && 'Show older'}
        </button>
      )}
    </>
  );
}

export function ActivityPage(): ReactNode {
  const loadFirstPage = useCallback((options: LoadOptions) => fetchAudit(undefined, options), []);
  const audit = useResource(loadFirstPage);

  return (
    <>
      <PageTitle area="Activity">{titleFor(audit.data)}</PageTitle>
      <ResourceView resource={audit}>{(page) => <EntryList firstPage={page} />}</ResourceView>
    </>
  );
}
