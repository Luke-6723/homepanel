import { ChevronRight, ScrollText } from 'lucide-react';
import { useId, useState } from 'react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { Time } from '../../components/Time';
import { Badge } from '../../components/ui/badge';
import { TableCell, TableRow, TableRowHead } from '../../components/ui/table';
import { Button } from '../../components/ui/button';
import { cn } from '../../components/ui/cn';
import { toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';
import { changeUnit } from './api';
import type { Unit, UnitAction } from './api';
import { actionNames, actionsFor, describeOutcome, riskOf, startupNames } from './words';

function StateTag({ unit }: { unit: Unit }): ReactNode {
  if (unit.state === 'failed') {
    return <Badge variant="error">Failed</Badge>;
  }
  if (unit.state === 'changing') {
    return <Badge variant="warning">Changing</Badge>;
  }
  if (unit.state === 'inactive') {
    return <Badge>Stopped</Badge>;
  }
  if (unit.detail === 'running') {
    return <Badge variant="success">Running</Badge>;
  }

  return <Badge variant="success">Active</Badge>;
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
      <div className="flex flex-wrap items-center gap-3">
        {actionsFor(unit).map((action) => (
          <Button
            key={action}
            size="sm"
            aria-disabled={busy !== null}
            onClick={() => {
              start(action);
            }}
          >
            {actionNames[action]}
          </Button>
        ))}
        <Button size="sm" variant="ghost" render={<Link to={`/logs?unit=${encodeURIComponent(unit.name)}`} />}>
          <ScrollText />
          View its log
        </Button>
      </div>
      <p role="status" className="empty:-mt-3">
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
    <span className="block pl-6 font-normal text-muted-foreground">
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
  let chevronTurn = '';
  if (isOpen) {
    chevronTurn = 'rotate-90';
  }

  return (
    <>
      <TableRow>
        <TableRowHead>
          <button
            type="button"
            data-slot="unit-name"
            className="flex min-h-7 cursor-pointer items-center gap-2 rounded-md text-left font-medium outline-none hover:text-link focus-visible:ring-2 focus-visible:ring-ring max-sm:min-h-11"
            aria-expanded={isOpen}
            {...(isOpen && { 'aria-controls': actionsId })}
            onClick={onToggle}
          >
            <ChevronRight
              className={cn('size-4 shrink-0 text-muted-foreground transition-transform', chevronTurn)}
            />
            {unit.name}
          </button>
          {unit.description !== '' && <span className="block pl-6 font-normal text-muted-foreground">{unit.description}</span>}
          <UnitTimes unit={unit} />
        </TableRowHead>
        <TableCell className="w-28 max-sm:w-26">
          <StateTag unit={unit} />
        </TableCell>
        <TableCell className="w-48 text-muted-foreground max-sm:hidden">{startupNames[unit.startup]}</TableCell>
      </TableRow>
      {isOpen && (
        <tr>
          <TableCell colSpan={3} id={actionsId} className="bg-muted pl-11!">
            <div className="flex flex-col gap-3">
              <p className="text-muted-foreground sm:hidden">
                Starts with the server: {startupNames[unit.startup]}
              </p>
              {unit.startup === 'masked' && <p>This unit is blocked, so it cannot be started.</p>}
              {unit.kind === 'other' && <p>This kind of unit cannot be changed here.</p>}
              <UnitActions unit={unit} />
            </div>
          </TableCell>
        </tr>
      )}
    </>
  );
}
