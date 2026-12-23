import { SearchX } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Button } from '../../components/ui/button';
import { Table, TableCell, TableHead, TableRow } from '../../components/ui/table';
import { EmptyState } from '../../components/EmptyState';
import { Badge } from '../../components/ui/badge';
import type { BadgeVariant } from '../../components/ui/badge';
import { Card } from '../../components/ui/card';
import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';
import { toIsoTime } from '../../lib/format';
import { fetchLogPage } from './api';
import type { LogEntry, LogPage } from './api';
import { useFollow } from './useFollow';

const exactTime = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'medium' });

const severe: Partial<Record<LogEntry['priority'], { name: string; variant: BadgeVariant }>> = {
  emergency: { name: 'Emergency', variant: 'error' },
  alert: { name: 'Alert', variant: 'error' },
  critical: { name: 'Critical', variant: 'error' },
  error: { name: 'Error', variant: 'error' },
  warning: { name: 'Warning', variant: 'warning' },
};

function LogRow({ entry }: { entry: LogEntry }): ReactNode {
  const severity = severe[entry.priority];

  return (
    <TableRow>
      <TableCell className="w-48 align-top text-muted-foreground max-sm:w-26">
        <time dateTime={toIsoTime(entry.at)}>{exactTime.format(entry.at * 1000)}</time>
      </TableCell>
      <TableCell>
        <span className="flex flex-wrap items-center gap-2 text-muted-foreground">
          {severity !== undefined && <Badge variant={severity.variant}>{severity.name}</Badge>}
          {entry.source}
          {entry.unit !== null && entry.unit !== `${entry.source}.service` && ` in ${entry.unit}`}
        </span>
        <span className="mt-0.5 block font-mono text-[13px] whitespace-pre-wrap wrap-anywhere">{entry.message}</span>
        {entry.is_shortened && <span className="block text-muted-foreground">The rest was left out.</span>}
      </TableCell>
    </TableRow>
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
      {entries.length === 0 && (
        <Card>
          <EmptyState Icon={SearchX}>Nothing in the log matches.</EmptyState>
        </Card>
      )}
      {entries.length > 0 && (
        <Card className="overflow-hidden">
          <Table className="table-fixed">
            <caption className="visually-hidden">Log entries, newest first</caption>
            <thead>
              <tr>
                <TableHead className="w-48 max-sm:w-26">
                  When
                </TableHead>
                <TableHead>Entry</TableHead>
              </tr>
            </thead>
            <tbody>
              {entries.map((entry) => (
                <LogRow key={entry.cursor} entry={entry} />
              ))}
            </tbody>
          </Table>
        </Card>
      )}
      {error !== null && <ErrorNotice error={error} />}
      {hasMore && (
        <Button className="self-start" aria-disabled={isLoading} onClick={loadOlder}>
          {isLoading && 'Loading'}
          {!isLoading && 'Show older'}
        </Button>
      )}
    </>
  );
}
