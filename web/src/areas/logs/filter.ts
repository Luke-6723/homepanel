/** What the form holds. It is kept in the page's address, so that it can be linked to. */
export interface Filter {
  unit: string;
  priority: string;
  period: string;
  from: string;
  to: string;
  text: string;
}

const HOUR = 60 * 60;
const DAY = 24 * HOUR;
const unitTypes = /\.(service|timer|socket|mount|target|path|scope|slice|swap|automount|device)$/;

const periodSeconds: Record<string, number> = {
  hour: HOUR,
  day: DAY,
  week: 7 * DAY,
  month: 30 * DAY,
};

export const periods = [
  { value: '', name: 'Any time' },
  { value: 'hour', name: 'Last hour' },
  { value: 'day', name: 'Last 24 hours' },
  { value: 'week', name: 'Last 7 days' },
  { value: 'month', name: 'Last 30 days' },
  { value: 'custom', name: 'From and to' },
];

export const priorityChoices = [
  { value: '', name: 'Everything' },
  { value: 'info', name: 'Information and worse' },
  { value: 'notice', name: 'Notices and worse' },
  { value: 'warning', name: 'Warnings and worse' },
  { value: 'error', name: 'Errors and worse' },
  { value: 'critical', name: 'Critical and worse' },
];

export function readFilter(address: URLSearchParams): Filter {
  const read = (name: string): string => address.get(name) ?? '';

  return {
    unit: read('unit'),
    priority: read('priority'),
    period: read('period'),
    from: read('from'),
    to: read('to'),
    text: read('text'),
  };
}

export function writeFilter(filter: Filter): URLSearchParams {
  const used = { ...filter, unit: completeUnit(filter.unit) };
  if (filter.period !== 'custom') {
    used.from = '';
    used.to = '';
  }

  return new URLSearchParams(Object.entries(used).filter(([, value]) => value !== ''));
}

/** People leave out the ending, which is almost always `.service`. */
function completeUnit(unit: string): string {
  const name = unit.trim();
  if (name === '' || unitTypes.test(name)) {
    return name;
  }

  return `${name}.service`;
}

/** The same filter as the server wants it, with times in seconds. */
export function toQuery(filter: Filter, now: number): URLSearchParams {
  const query = new URLSearchParams();
  const set = (name: string, value: string | number | undefined): void => {
    if (value !== undefined && value !== '') {
      query.set(name, String(value));
    }
  };

  set('unit', filter.unit);
  set('priority', filter.priority);
  set('text', filter.text);
  if (filter.period === 'custom') {
    set('since', toSeconds(filter.from));
    set('until', toSeconds(filter.to));
  }
  const length = periodSeconds[filter.period];
  if (length !== undefined) {
    set('since', now - length);
  }

  return query;
}

function toSeconds(localTime: string): number | undefined {
  const time = new Date(localTime).getTime();
  if (Number.isNaN(time)) {
    return undefined;
  }

  return Math.floor(time / 1000);
}

/** New entries cannot be older than the end of the period. */
export function canFollow(filter: Filter): boolean {
  return filter.period !== 'custom' || filter.to === '';
}
