import { useCallback, useMemo, useState } from 'react';
import type { ReactNode } from 'react';
import { useSearchParams } from 'react-router';

import { PageTitle } from '../../components/PageTitle';
import { CardSkeleton } from '../../components/Skeleton';
import { ResourceView } from '../../components/ResourceView';
import { Card } from '../../components/ui/card';
import type { LoadOptions } from '../../lib/api';
import { useResource } from '../../lib/useResource';
import { LogFilterForm } from './LogFilterForm';
import { LogList } from './LogList';
import { fetchLogPage } from './api';
import { canFollow, readFilter, toQuery, writeFilter } from './filter';
import type { Filter } from './filter';

function titleFor({ unit }: Filter): string {
  if (unit === '') {
    return 'Log of this server';
  }

  return `Log of ${unit}`;
}

interface LogResultProps {
  filter: Filter;
  isFollowing: boolean;
}

/** Give it a new `key` for every search. */
function LogResult({ filter, isFollowing }: LogResultProps): ReactNode {
  const [query] = useState(() => toQuery(filter, Math.floor(Date.now() / 1000)));
  const load = useCallback(
    (options: LoadOptions) => fetchLogPage(query, undefined, options),
    [query],
  );
  const firstPage = useResource(load);
  const isSearching = filter.text !== '' && firstPage.data === null && firstPage.error === null;

  return (
    <>
      {isSearching && <p>Searching a large log can take a minute. A unit or a time helps.</p>}
      <ResourceView resource={firstPage} name="entries" skeleton={<CardSkeleton />}>
        {(page) => <LogList query={query} firstPage={page} isFollowing={isFollowing} />}
      </ResourceView>
    </>
  );
}

export function LogsPage(): ReactNode {
  const [address, setAddress] = useSearchParams();
  const [searches, setSearches] = useState(0);
  const [wantsLive, setWantsLive] = useState(false);
  const filter = useMemo(() => readFilter(address), [address]);
  const isFollowable = canFollow(filter);

  const apply = (next: Filter): void => {
    setAddress(writeFilter(next));
    setSearches((count) => count + 1);
  };

  return (
    <>
      <PageTitle area="Logs">{titleFor(filter)}</PageTitle>
      <Card className="gap-3 p-5 max-sm:p-4">
        <LogFilterForm key={`form ${address.toString()}`} applied={filter} onApply={apply} />
        <label className="choice">
          <input
            type="checkbox"
            checked={wantsLive && isFollowable}
            disabled={!isFollowable}
            onChange={(event) => {
              setWantsLive(event.target.checked);
            }}
          />
          Follow live, new entries appear at the top
        </label>
      </Card>
      <LogResult
        key={`${String(searches)} ${address.toString()}`}
        filter={filter}
        isFollowing={wantsLive && isFollowable}
      />
    </>
  );
}
