import type { ReactNode } from 'react';

import { countOf } from '../../lib/format';
import { useProblems } from './useProblems';

export function ProblemCount(): ReactNode {
  const { data } = useProblems();
  if (data === null || data.length === 0) {
    return null;
  }

  return (
    <>
      {' '}
      <span className="inline-grid h-5 min-w-5 place-content-center rounded-full bg-destructive px-1.5 text-xs font-semibold text-white">
        <span aria-hidden="true">{data.length}</span>
        <span className="visually-hidden">{countOf(data.length, 'problem', 'problems')}</span>
      </span>
    </>
  );
}
