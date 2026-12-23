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
      <span className="count">
        <span aria-hidden="true">{data.length}</span>
        <span className="visually-hidden">{countOf(data.length, 'problem', 'problems')}</span>
      </span>
    </>
  );
}
