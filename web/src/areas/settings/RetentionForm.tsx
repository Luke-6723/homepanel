import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { ResourceView } from '../../components/ResourceView';
import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';
import { countOf } from '../../lib/format';
import { changeRetention, fetchRetention } from '../../lib/metrics';
import { useResource } from '../../lib/useResource';

function RetentionFields({ firstDays }: { firstDays: number }): ReactNode {
  const [savedDays, setSavedDays] = useState(firstDays);
  const [days, setDays] = useState(String(firstDays));
  const [error, setError] = useState<ApiError | null>(null);
  const [isSaved, setIsSaved] = useState(false);
  const [isConfirming, setIsConfirming] = useState(false);
  const period = countOf(Number(days), 'day', 'days');

  const save = async (confirmation?: string): Promise<void> => {
    const saved = await changeRetention(Number(days), confirmation);
    setSavedDays(saved.days);
    setIsSaved(true);
  };

  const submit = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    setError(null);
    setIsSaved(false);
    if (Number(days) < savedDays) {
      setIsConfirming(true);
      return;
    }

    save().catch((reason: unknown) => {
      setError(toApiError(reason));
    });
  };

  return (
    <>
      <form className="fields" onSubmit={submit}>
        <label>
          Days to keep
          <input
            name="days"
            type="number"
            inputMode="numeric"
            min={1}
            max={365}
            step={1}
            required
            aria-describedby="days-help"
            value={days}
            onChange={(event) => {
              setDays(event.target.value);
              setIsSaved(false);
            }}
          />
        </label>
        <p id="days-help" className="secondary">
          From 1 to 365. This is for the charts on Overview.
        </p>
        {error !== null && <ErrorNotice error={error} />}
        <div className="row">
          <button type="submit" className="primary">
            Save
          </button>
          <span role="status">{isSaved && 'Saved'}</span>
        </div>
      </form>
      {isConfirming && (
        <ConfirmDialog
          title="Delete older history?"
          action="Delete history"
          expected={period}
          onConfirm={save}
          onClose={() => {
            setIsConfirming(false);
          }}
        >
          <p>
            All processor, memory, network, disk activity and temperature history older than {period}{' '}
            is deleted. It cannot be brought back.
          </p>
        </ConfirmDialog>
      )}
    </>
  );
}

export function RetentionForm(): ReactNode {
  const retention = useResource(fetchRetention);

  return (
    <section className="panel">
      <h2>History of readings</h2>
      <ResourceView resource={retention}>
        {(loaded) => <RetentionFields firstDays={loaded.days} />}
      </ResourceView>
    </section>
  );
}
