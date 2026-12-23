import { useId, useState } from 'react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { Time } from '../../components/Time';
import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';
import { changeUnit } from './api';
import type { Unit, UnitAction } from './api';
import { actionNames, actionsFor, describeOutcome, riskOf, startupNames } from './words';

function StateTag({ unit }: { unit: Unit }): ReactNode {
  if (unit.state === 'failed') {
    return <span className="tag failed">Failed</span>;
  }
  if (unit.state === 'changing') {
    return <span className="tag warning">Changing</span>;
  }
  if (unit.state === 'inactive') {
    return <span className="secondary">Stopped</span>;
  }
  if (unit.detail === 'running') {
    return <span className="tag">Running</span>;
  }

  return <span className="tag">Active</span>;
}

function UnitActions({ unit }: { unit: Unit }): ReactNode {
  const [asked, setAsked] = useState<UnitAction | null>(null);
  const [busy, setBusy] = useState<UnitAction | null>(null);
  const [message, setMessage] = useState('');
  const [error, setError] = useState<ApiError | null>(null);

  const run = async (action: UnitAction, isRiskAccepted: boolean): Promise<void> => {
    setMessage('');
    setError(null);
    const outcome = await changeUnit(unit.name, action, isRiskAccepted);
    setMessage(describeOutcome(unit, action, outcome));
  };

  const start = (action: UnitAction): void => {
    if (busy !== null) {
      return;
    }
    if (riskOf(unit, action).length > 0) {
      setAsked(action);
      return;
    }

    setBusy(action);
    run(action, false)
      .catch((reason: unknown) => {
        setError(toApiError(reason));
      })
      .finally(() => {
        setBusy(null);
      });
  };

  return (
    <>
      <div className="row">
        {actionsFor(unit).map((action) => (
          <button
            key={action}
            type="button"
            aria-disabled={busy !== null}
            onClick={() => {
              start(action);
            }}
          >
            {actionNames[action]}
          </button>
        ))}
        <Link className="standalone-link" to={`/logs?unit=${encodeURIComponent(unit.name)}`}>
          View its log
        </Link>
      </div>
      <p role="status">
        {busy !== null && 'Working on it'}
        {busy === null && message}
      </p>
      {error !== null && <ErrorNotice error={error} />}
      {asked !== null && (
        <ConfirmDialog
          title={`${actionNames[asked]}: ${unit.name}?`}
          action={actionNames[asked]}
          onConfirm={() => run(asked, true)}
          onClose={() => {
            setAsked(null);
          }}
        >
          <p>
            <strong>You may lose access to this server.</strong>
          </p>
          {riskOf(unit, asked).map((risk) => (
            <p key={risk}>{risk}</p>
          ))}
        </ConfirmDialog>
      )}
    </>
  );
}

function UnitTimes({ unit }: { unit: Unit }): ReactNode {
  if (unit.kind !== 'timer') {
    return null;
  }

  return (
    <span className="secondary line">
      {unit.next_run !== null && (
        <>
          Next run <Time at={unit.next_run} />
        </>
      )}
      {unit.next_run === null && 'No next run planned'}
      {unit.last_run !== null && (
        <>
          , last run <Time at={unit.last_run} />
        </>
      )}
    </span>
  );
}

interface UnitRowProps {
  unit: Unit;
  isOpen: boolean;
  onToggle: () => void;
}

export function UnitRow({ unit, isOpen, onToggle }: UnitRowProps): ReactNode {
  const actionsId = useId();

  return (
    <>
      <tr {...(isOpen && { className: 'unit-open' })}>
        <th scope="row">
          <button
            type="button"
            className="unit-name"
            aria-expanded={isOpen}
            {...(isOpen && { 'aria-controls': actionsId })}
            onClick={onToggle}
          >
            {unit.name}
          </button>
          {unit.description !== '' && <span className="secondary line">{unit.description}</span>}
          <UnitTimes unit={unit} />
        </th>
        <td className="unit-state">
          <StateTag unit={unit} />
        </td>
        <td className="unit-startup">{startupNames[unit.startup]}</td>
      </tr>
      {isOpen && (
        <tr>
          <td colSpan={3} id={actionsId}>
            <p className="secondary unit-startup-text">
              Starts with the server: {startupNames[unit.startup]}
            </p>
            {unit.startup === 'masked' && <p>This unit is blocked, so it cannot be started.</p>}
            {unit.kind === 'other' && <p>This kind of unit cannot be changed here.</p>}
            <UnitActions unit={unit} />
          </td>
        </tr>
      )}
    </>
  );
}
