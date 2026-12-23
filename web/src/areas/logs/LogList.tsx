import { useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';
import { toIsoTime } from '../../lib/format';
import { fetchLogPage } from './api';
import type { LogEntry, LogPage } from './api';
import { useFollow } from './useFollow';

const exactTime = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'medium' });

const severe: Partial<Record<LogEntry['priority'], { name: string; className: string }>> = {
  emergency: { name: 'Emergency', className: 'tag failed' },
  alert: { name: 'Alert', className: 'tag failed' },
  critical: { name: 'Critical', className: 'tag failed' },
  error: { name: 'Error', className: 'tag failed' },
  warning: { name: 'Warning', className: 'tag warning' },
};

function LogRow({ entry }: { entry: LogEntry }): ReactNode {
  const severity = severe[entry.priority];

  return (
    <tr>
      <td className="log-time">
        <time dateTime={toIsoTime(entry.at)}>{exactTime.format(entry.at * 1000)}</time>
      </td>
      <td>
        <span className="log-source secondary">
          {severity !== undefined && <span className={severity.className}>{severity.name}</span>}
          {entry.source}
          {entry.unit !== null && entry.unit !== `${entry.source}.service` && ` in ${entry.unit}`}
        </span>
        <span className="log-message">{entry.message}</span>
        {entry.is_shortened && <span className="secondary line">The rest was left out.</span>}
      </td>
    </tr>
  );
}

interface LogListProps {
  query: URLSearchParams;
  firstPage: LogPage;
  isFollowing: boolean;
}

export function LogList({ query, firstPage, isFollowing }: LogListProps): ReactNode {
  const [olderPages, setOlderPages] = useState<LogPage[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<ApiError | null>(null);
  const followed = useFollow(query, firstPage.entries[0]?.cursor, isFollowing);
  const pages = [firstPage, ...olderPages];
  const loaded = pages.flatMap((page) => page.entries);
  const entries = [...followed.entries, ...loaded];
  const hasMore = pages.at(-1)?.has_more === true;

  const loadOlder = (): void => {
    if (isLoading) {
      return;
    }
    setIsLoading(true);
    setError(null);

    fetchLogPage(query, loaded.at(-1)?.cursor)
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

  return (
    <>
      {followed.error !== null && <ErrorNotice error={followed.error} />}
      {entries.length === 0 && <p>Nothing in the log matches.</p>}
      {entries.length > 0 && (
        <table className="log">
          <caption className="visually-hidden">Log entries, newest first</caption>
          <thead>
            <tr>
              <th scope="col" className="log-time">
                When
              </th>
              <th scope="col">Entry</th>
            </tr>
          </thead>
          <tbody>
            {entries.map((entry) => (
              <LogRow key={entry.cursor} entry={entry} />
            ))}
          </tbody>
        </table>
      )}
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
