import { CircleCheck, SearchX } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';
import { useSearchParams } from 'react-router';

import { PageTitle } from '../../components/PageTitle';
import { CardSkeleton, Skeleton } from '../../components/Skeleton';
import { ResourceView } from '../../components/ResourceView';
import { Table, TableHead } from '../../components/ui/table';
import { EmptyState } from '../../components/EmptyState';
import { Card } from '../../components/ui/card';
import { countOf } from '../../lib/format';
import { useLive } from '../../lib/useLive';
import { isLoading } from '../../lib/useResource';
import { UnitRow } from './UnitRow';
import { unitsSchema } from './api';
import type { Unit } from './api';
import { titleFor } from './words';

const kinds = [
  { value: 'service', name: 'Services' },
  { value: 'timer', name: 'Timers' },
  { value: 'socket', name: 'Sockets' },
  { value: 'all', name: 'All' },
];

interface Filter {
  text: string;
  kind: string;
  isFailedOnly: boolean;
}

function matches(unit: Unit, { text, kind, isFailedOnly }: Filter): boolean {
  if (isFailedOnly) {
    if (unit.state !== 'failed') {
      return false;
    }
  } else if (kind !== 'all' && unit.kind !== kind) {
    return false;
  }

  return `${unit.name} ${unit.description}`.toLowerCase().includes(text.trim().toLowerCase());
}

function toParameters({ text, kind, isFailedOnly }: Filter): Record<string, string> {
  return {
    ...(text !== '' && { search: text }),
    ...(kind !== 'service' && { type: kind }),
    ...(isFailedOnly && { failed: '1' }),
  };
}

function UnitTable({ units, filter }: { units: Unit[]; filter: Filter }): ReactNode {
  const [openUnit, setOpenUnit] = useState<string | null>(null);
  const shown = units.filter((unit) => matches(unit, filter));

  if (shown.length === 0 && filter.isFailedOnly && filter.text === '') {
    return (
      <Card>
        <EmptyState Icon={CircleCheck}>Nothing has failed.</EmptyState>
      </Card>
    );
  }
  if (shown.length === 0) {
    return (
      <Card>
        <EmptyState Icon={SearchX}>Nothing matches. Try another word or type.</EmptyState>
      </Card>
    );
  }

  return (
    <>
      <p className="text-sm text-muted-foreground" role="status">
        {countOf(shown.length, 'unit', 'units')}
      </p>
      <Card className="overflow-hidden">
        <Table className="table-fixed">
          <caption className="visually-hidden">Units of the service manager</caption>
          <thead>
            <tr>
              <TableHead>Name</TableHead>
              <TableHead className="w-28 max-sm:w-26">
                State
              </TableHead>
              <TableHead className="w-48 max-sm:hidden">
                Starts with the server
              </TableHead>
            </tr>
          </thead>
          <tbody>
            {shown.map((unit) => (
              <UnitRow
                key={unit.name}
                unit={unit}
                isOpen={unit.name === openUnit}
                onToggle={() => {
                  setOpenUnit((current) => {
                    if (current === unit.name) {
                      return null;
                    }
                    return unit.name;
                  });
                }}
              />
            ))}
          </tbody>
        </Table>
      </Card>
    </>
  );
}

export function ServicesPage(): ReactNode {
  const units = useLive(unitsSchema, '/services/live');
  const [parameters, setParameters] = useSearchParams();
  const filter: Filter = {
    text: parameters.get('search') ?? '',
    kind: parameters.get('type') ?? 'service',
    isFailedOnly: parameters.has('failed'),
  };

  const change = (changed: Partial<Filter>): void => {
    setParameters(toParameters({ ...filter, ...changed }), { replace: true });
  };

  return (
    <>
      <PageTitle area="Services" isLoading={isLoading(units)}>{titleFor(units.data)}</PageTitle>
      <search className="flex flex-wrap items-end gap-3">
        <label className="flex-[1_1_220px]">
          Search
          <input
            type="search"
            value={filter.text}
            onChange={(event) => {
              change({ text: event.target.value });
            }}
          />
        </label>
        <label>
          Type
          <select
            value={filter.kind}
            disabled={filter.isFailedOnly}
            onChange={(event) => {
              change({ kind: event.target.value });
            }}
          >
            {kinds.map(({ value, name }) => (
              <option key={value} value={value}>
                {name}
              </option>
            ))}
          </select>
        </label>
        <label className="choice">
          <input
            type="checkbox"
            checked={filter.isFailedOnly}
            onChange={(event) => {
              change({ isFailedOnly: event.target.checked });
            }}
          />
          Failed only
        </label>
      </search>
      <ResourceView
        resource={units}
        name="units"
        skeleton={
          <>
            <Skeleton className="w-20" />
            <CardSkeleton />
          </>
        }
      >
        {(loaded) => <UnitTable units={loaded} filter={filter} />}
      </ResourceView>
    </>
  );
}
