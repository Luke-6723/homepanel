import type { ReactNode } from 'react';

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
  partition: 'The disk could not be partitioned. What was on it may be lost.',
  format: 'The filesystem could not be made. What was on the disk is lost.',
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
      <div className="notice" role="alert">
        <div className="notice-text">
          <strong>Preparing {preparation.disk} failed</strong>
          <p>{failures[preparation.step]}</p>
          <pre>{preparation.error}</pre>
        </div>
      </div>
    );
  }

  return (
    <p className="panel" role="status">
      {preparation.is_finished && doneText(preparation)}
      {!preparation.is_finished && `Preparing ${preparation.disk}: ${steps[preparation.step]}.`}
    </p>
  );
}
