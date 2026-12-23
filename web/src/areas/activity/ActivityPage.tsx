import { History } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { PageTitle } from '../../components/PageTitle';
import { CardSkeleton } from '../../components/Skeleton';
import { ResourceView } from '../../components/ResourceView';
import { Time } from '../../components/Time';
import { Badge } from '../../components/ui/badge';
import { Button } from '../../components/ui/button';
import { Table, TableCell, TableHead, TableRow } from '../../components/ui/table';
import { EmptyState } from '../../components/EmptyState';
import { Card } from '../../components/ui/card';
import { fetchAudit, toApiError } from '../../lib/api';
import type { ApiError, LoadOptions } from '../../lib/api';
import { countOf, describeEntry } from '../../lib/format';
import type { AuditEntry, AuditPage } from '../../lib/schemas';
import { isLoading, useResource } from '../../lib/useResource';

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
    return <Badge variant="error">Failed</Badge>;
  }

  return <Badge variant="success">Done</Badge>;
}

function rowId(entryId: number): string {
  return `entry-${String(entryId)}`;
}

function EntryRow({ entry }: { entry: AuditEntry }): ReactNode {
  return (
    <TableRow id={rowId(entry.id)} tabIndex={-1}>
      <TableCell className="w-48 text-muted-foreground max-sm:w-26">
        <Time at={entry.at} />
      </TableCell>
      <TableCell className="wrap-anywhere">
        {describeEntry(entry)}
        {entry.detail !== '' && <span className="block text-muted-foreground">{entry.detail}</span>}
        <span className="block text-muted-foreground">From {entry.client_address}</span>
      </TableCell>
      <TableCell>
        <ResultTag result={entry.result} />
      </TableCell>
    </TableRow>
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
    return (
      <Card>
        <EmptyState Icon={History}>
          Nothing has happened yet. Sign-ins and changes will be listed here.
        </EmptyState>
      </Card>
    );
  }

  return (
    <>
      <Card className="overflow-hidden">
        <Table>
          <caption className="visually-hidden">Sign-ins and changes, newest first</caption>
          <thead>
            <tr>
              <TableHead>When</TableHead>
              <TableHead>What</TableHead>
              <TableHead className="w-28">Result</TableHead>
            </tr>
          </thead>
          <tbody>
            {entries.map((entry) => (
              <EntryRow key={entry.id} entry={entry} />
            ))}
          </tbody>
        </Table>
      </Card>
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

export function ActivityPage(): ReactNode {
  const loadFirstPage = useCallback((options: LoadOptions) => fetchAudit(undefined, options), []);
  const audit = useResource(loadFirstPage);

  return (
    <>
      <PageTitle area="Activity" isLoading={isLoading(audit)}>{titleFor(audit.data)}</PageTitle>
      <ResourceView resource={audit} name="entries" skeleton={<CardSkeleton />}>
        {(page) => <EntryList firstPage={page} />}
      </ResourceView>
    </>
  );
}
