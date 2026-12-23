import { BellOff } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { EmptyState } from '../../components/EmptyState';
import { ResourceView } from '../../components/ResourceView';
import { Section } from '../../components/Section';
import { Time } from '../../components/Time';
import { Badge } from '../../components/ui/badge';
import { Button } from '../../components/ui/button';
import { CardPanel } from '../../components/ui/card';
import { Table, TableCell, TableHead, TableRow } from '../../components/ui/table';
import type { LoadOptions } from '../../lib/api';
import { useResource } from '../../lib/useResource';
import { channelNames, fetchHistory } from './api';
import type { Alert, Delivery, History } from './api';

const REFRESH_MS = 10_000;

function EventTag({ event }: { event: Alert['event'] }): ReactNode {
  if (event === 'started') {
    return <Badge variant="warning">Problem</Badge>;
  }
  if (event === 'ended') {
    return <Badge>Ended</Badge>;
  }

  return <Badge variant="warning">Sign-in</Badge>;
}

function DeliveryState({ delivery }: { delivery: Delivery }): ReactNode {
  const name = channelNames[delivery.channel];
  if (delivery.status === 'sent') {
    return <p>{name}: sent</p>;
  }
  if (delivery.status === 'failed') {
    return (
      <div>
        <p>
          {name}: <Badge variant="error">Not sent</Badge>
        </p>
        <p className="text-sm text-muted-foreground">{delivery.error}</p>
      </div>
    );
  }
  if (delivery.error === null) {
    return <p>{name}: waiting</p>;
  }

  return (
    <div>
      <p>
        {name}: <Badge variant="warning">Trying again</Badge>
      </p>
      <p className="text-sm text-muted-foreground">{delivery.error}</p>
      {delivery.next_attempt_at !== null && (
        <p className="text-sm text-muted-foreground">
          Next try <Time at={delivery.next_attempt_at} />
        </p>
      )}
    </div>
  );
}

function rowId(alertId: number): string {
  return `alert-${String(alertId)}`;
}

function AlertRow({ alert }: { alert: Alert }): ReactNode {
  return (
    <TableRow id={rowId(alert.id)} tabIndex={-1}>
      <TableCell className="w-44 align-top text-muted-foreground max-sm:w-26">
        <Time at={alert.at} />
      </TableCell>
      <TableCell>
        <EventTag event={alert.event} /> {alert.title}
        {alert.detail !== '' && <span className="block text-muted-foreground">{alert.detail}</span>}
      </TableCell>
      <TableCell className="w-1/3 align-top wrap-anywhere">
        {alert.deliveries.length === 0 && 'Not sent, nothing was set up'}
        {alert.deliveries.map((delivery) => (
          <DeliveryState key={delivery.channel} delivery={delivery} />
        ))}
      </TableCell>
    </TableRow>
  );
}

function AlertTable({ alerts }: { alerts: Alert[] }): ReactNode {
  return (
    <Table>
      <caption className="visually-hidden">Alerts, newest first</caption>
      <thead>
        <tr>
          <TableHead>When</TableHead>
          <TableHead>What</TableHead>
          <TableHead>Delivery</TableHead>
        </tr>
      </thead>
      <tbody>
        {alerts.map((alert) => (
          <AlertRow key={alert.id} alert={alert} />
        ))}
      </tbody>
    </Table>
  );
}

export function AlertHistory(): ReactNode {
  const [pageCount, setPageCount] = useState(1);
  const load = useCallback(
    (options: LoadOptions) => fetchHistory(pageCount, options),
    [pageCount],
  );
  const history = useResource<History>(load, REFRESH_MS);
  /** Where the list ended when older alerts were asked for. */
  const lastShownId = useRef<number | null>(null);
  const alerts = history.data?.alerts;

  useEffect(() => {
    const older = alerts?.find((alert) => alert.id < (lastShownId.current ?? 0));
    if (older !== undefined) {
      lastShownId.current = null;
      document.getElementById(rowId(older.id))?.focus();
    }
  }, [alerts]);

  const showOlder = (): void => {
    lastShownId.current = alerts?.at(-1)?.id ?? null;
    setPageCount(pageCount + 1);
  };

  return (
    <Section title="History" description="Alerts of the last 90 days.">
      <ResourceView resource={history} name="history">
        {(loaded) => (
          <>
            {loaded.alerts.length === 0 && (
              <EmptyState Icon={BellOff}>No alert has been sent yet.</EmptyState>
            )}
            {loaded.alerts.length > 0 && <AlertTable alerts={loaded.alerts} />}
            {loaded.has_more && (
              <CardPanel className="border-t pt-4">
                <Button onClick={showOlder}>Show older</Button>
              </CardPanel>
            )}
          </>
        )}
      </ResourceView>
    </Section>
  );
}
