import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { ResourceView } from '../../components/ResourceView';
import { Time } from '../../components/Time';
import type { LoadOptions } from '../../lib/api';
import { useResource } from '../../lib/useResource';
import { channelNames, fetchHistory } from './api';
import type { Alert, Delivery, History } from './api';

const REFRESH_MS = 10_000;

function EventTag({ event }: { event: Alert['event'] }): ReactNode {
  if (event === 'started') {
    return <span className="tag warning">Problem</span>;
  }
  if (event === 'ended') {
    return <span className="tag">Ended</span>;
  }

  return <span className="tag warning">Sign-in</span>;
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
          {name}: <span className="tag failed">Not sent</span>
        </p>
        <p className="secondary">{delivery.error}</p>
      </div>
    );
  }
  if (delivery.error === null) {
    return <p>{name}: waiting</p>;
  }

  return (
    <div>
      <p>
        {name}: <span className="tag warning">Trying again</span>
      </p>
      <p className="secondary">{delivery.error}</p>
      {delivery.next_attempt_at !== null && (
        <p className="secondary">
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
    <tr id={rowId(alert.id)} tabIndex={-1}>
      <td className="when">
        <Time at={alert.at} />
      </td>
      <td>
        <EventTag event={alert.event} /> {alert.title}
        {alert.detail !== '' && <span className="secondary line">{alert.detail}</span>}
      </td>
      <td className="alert-delivery">
        {alert.deliveries.length === 0 && 'Not sent, nothing was set up'}
        {alert.deliveries.map((delivery) => (
          <DeliveryState key={delivery.channel} delivery={delivery} />
        ))}
      </td>
    </tr>
  );
}

function AlertTable({ alerts }: { alerts: Alert[] }): ReactNode {
  return (
    <table>
      <caption className="visually-hidden">Alerts, newest first</caption>
      <thead>
        <tr>
          <th scope="col">When</th>
          <th scope="col">What</th>
          <th scope="col">Delivery</th>
        </tr>
      </thead>
      <tbody>
        {alerts.map((alert) => (
          <AlertRow key={alert.id} alert={alert} />
        ))}
      </tbody>
    </table>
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
    <section className="alert-history">
      <h2>History</h2>
      <ResourceView resource={history}>
        {(loaded) => (
          <>
            {loaded.alerts.length === 0 && (
              <p>No alert has been sent yet. Alerts of the last 90 days will be listed here.</p>
            )}
            {loaded.alerts.length > 0 && <AlertTable alerts={loaded.alerts} />}
            {loaded.has_more && (
              <button type="button" className="fit" onClick={showOlder}>
                Show older
              </button>
            )}
          </>
        )}
      </ResourceView>
    </section>
  );
}
