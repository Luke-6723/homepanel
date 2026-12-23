import type { ReactNode } from 'react';

import { Notice } from '../../components/Notice';
import type { Preparation } from './api';

const steps: Record<Preparation['step'], string> = {
  check: 'Checking once more that the disk is unused',
  partition: 'Erasing the disk and making a partition',
  format: 'Making the filesystem. This can take several minutes',
  mount: 'Mounting it',
  add_to_pool: 'Adding it to the pool',
};

const failures: Record<Preparation['step'], string> = {
  check: 'The disk was not erased.',
  partition: 'What was on the disk may be lost.',
  format: 'What was on the disk is lost.',
  mount: 'The disk is formatted, but could not be mounted.',
  add_to_pool: 'The disk is formatted and mounted, but could not be added to the pool.',
};

function doneText(preparation: Preparation): string {
  const text = `${preparation.disk} is ready at ${preparation.mount_point}`;
  if (preparation.pool === null) {
    return `${text}.`;
  }

  return `${text} and is part of the pool ${preparation.pool}.`;
}

/** The disk that is being prepared, or how the last one went. */
export function PreparationNotice({ preparation }: { preparation: Preparation }): ReactNode {
  if (preparation.error !== null) {
    return (
      <Notice variant="error" role="alert">
        <p className="font-semibold">
          {preparation.is_interrupted && `Preparing ${preparation.disk} was interrupted`}
          {!preparation.is_interrupted && `Preparing ${preparation.disk} failed`}
        </p>
        <p>{failures[preparation.step]}</p>
        <pre>{preparation.error}</pre>
      </Notice>
    );
  }

  return (
    <Notice variant="info">
      <p role="status">
        {preparation.is_finished && doneText(preparation)}
        {!preparation.is_finished && `Preparing ${preparation.disk}: ${steps[preparation.step]}.`}
      </p>
    </Notice>
  );
}
