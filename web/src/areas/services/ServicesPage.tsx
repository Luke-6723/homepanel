import { useState } from 'react';
import type { ReactNode } from 'react';
import { useSearchParams } from 'react-router';

import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { countOf } from '../../lib/format';
import { useLive } from '../../lib/useLive';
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
    return <p>Nothing has failed.</p>;
  }
  if (shown.length === 0) {
    return <p>Nothing matches. Try another word or type.</p>;
  }

  return (
    <>
      <p className="secondary" role="status">
        {countOf(shown.length, 'unit', 'units')}
      </p>
      <table className="units">
        <caption className="visually-hidden">Units of the service manager</caption>
        <thead>
          <tr>
            <th scope="col">Name</th>
            <th scope="col" className="unit-state">
              State
            </th>
            <th scope="col" className="unit-startup">
              Starts with the server
            </th>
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
      </table>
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
      <PageTitle area="Services">{titleFor(units.data)}</PageTitle>
      <search className="filters">
        <label className="filter-text">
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
      <ResourceView resource={units}>
        {(loaded) => <UnitTable units={loaded} filter={filter} />}
      </ResourceView>
    </>
  );
}
